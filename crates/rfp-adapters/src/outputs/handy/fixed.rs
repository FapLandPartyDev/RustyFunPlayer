use std::{io, sync::Arc, time::Duration};

use rfp_core::{
    axis::AxisId,
    keyframes::Keyframes,
    math::{self, Interpolation},
    output::AxisOutputSettings,
};
use tokio::{
    sync::watch,
    time::{Instant, MissedTickBehavior, interval_at},
};
use tokio_util::sync::CancellationToken;

use crate::playback::{PlaybackClient, PlaybackClock, PlaybackSnapshot, PlaybackStatus};

use super::{
    Api, Append, Feedback, HandyError, MotionSettings, Point, cleanup, clock::Clock,
    script::Transform,
};

const BATCH_PERIOD: Duration = Duration::from_millis(350);
const LOCAL_POINTS: usize = 200;
/// Age after which a new stream measures the server clock again.
const CLOCK_REFRESH: Duration = Duration::from_secs(600);
const SYNC_FIRST: Duration = Duration::from_secs(2);
const SYNC_LATER: Duration = Duration::from_secs(10);
/// Media position error, in seconds, that counts as a seek.
const SEEK_THRESHOLD: f64 = 0.45;

pub(super) async fn run(
    api: &Api,
    playback: PlaybackClient<io::Error>,
    mut configuration: watch::Receiver<MotionSettings>,
    report: &watch::Sender<Feedback>,
    stop: &CancellationToken,
) -> Result<(), HandyError> {
    let mut estimate: Option<Clock> = None;
    loop {
        let settings = *configuration.borrow_and_update();
        if stop.is_cancelled() {
            return Ok(());
        }
        if settings.range.enabled {
            let clock = match estimate {
                Some(clock) if clock.age() < CLOCK_REFRESH => clock,
                _ => {
                    let clock = tokio::select! {
                        biased;
                        () = stop.cancelled() => return Ok(()),
                        clock = Clock::sample(api) => clock?,
                    };
                    estimate = Some(clock);
                    clock
                }
            };
            let state = match api.hsp_setup().await {
                Ok(state) => state,
                Err(error) => {
                    // Setup may have been applied even if the reply was lost.
                    return cleanup(Err(error), api.idle().await);
                }
            };
            report.send_modify(|state| state.connected = true);
            let result = send(api, &playback, &configuration, report, stop, clock, state).await;
            cleanup(result, halt(api).await)?;
        } else {
            report.send_modify(|state| state.connected = true);
            tokio::select! {
                biased;
                () = stop.cancelled() => return Ok(()),
                result = configuration.changed() => {
                    if result.is_err() {
                        return Ok(());
                    }
                }
            }
        }
    }
}

async fn halt(api: &Api) -> Result<(), HandyError> {
    let stopped = api.hsp_stop().await;
    let idle = api.idle().await;
    cleanup(stopped, idle)
}

/// Streams the axis until the stream must be rebuilt. Returning `Ok` halts
/// the device stream so that `run` can start a new one.
async fn send(
    api: &Api,
    playback: &PlaybackClient<io::Error>,
    configuration: &watch::Receiver<MotionSettings>,
    report: &watch::Sender<Feedback>,
    stop: &CancellationToken,
    clock: Clock,
    mut device: super::StreamState,
) -> Result<(), HandyError> {
    let mut configuration = configuration.clone();
    if configuration.has_changed().unwrap_or(true) || stop.is_cancelled() {
        return Ok(());
    }
    let settings = *configuration.borrow();
    let speed_limit = playback.axis_speed_limit(settings.axis);
    let position = api.slider_position().await?;
    let mut planner = PointPlanner::new(settings.range, position, speed_limit)?;
    let origin = Instant::now();
    let lead = clock.lead();
    let mut samples = interval_at(origin, settings.interval);
    samples.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut refills = interval_at(origin + BATCH_PERIOD, BATCH_PERIOD);
    refills.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut pending = Vec::<Point>::with_capacity(LOCAL_POINTS);
    if let Some(anchor) = planner.previous {
        pending.push(anchor);
    }
    let mut active = false;
    // The instant at which the device plays stream time zero. A point stamped
    // at `origin.elapsed() + lead` plays `lead` plus this offset later.
    let mut device_zero = origin;
    let mut media = MediaWatch::new(playback.clock(), origin);
    let mut ahead = ScriptAhead::new(&playback.snapshot(), settings.axis);
    // The script position and stream time of the last script sample.
    let mut last_sample: Option<(f64, u64)> = None;
    let mut next_sync: Option<(Instant, f64)> = None;
    loop {
        if !matches!(playback.status(), PlaybackStatus::Running) {
            return Err(HandyError::Playback);
        }
        if playback.axis_speed_limit(settings.axis) != speed_limit {
            // Samples already queued on the device belong to the old cap.
            return Ok(());
        }
        tokio::select! {
            biased;
            () = stop.cancelled() => return Ok(()),
            changed = configuration.changed() => {
                // As upstream, a new range maps later points without halting
                // the stream. Other changes rebuild it.
                let next = *configuration.borrow_and_update();
                if changed.is_err() || !keeps_stream(settings, next) || !planner.set_range(next.range) {
                    return Ok(());
                }
            },
            _ = refills.tick() => {
                let refreshed = ScriptAhead::new(&playback.snapshot(), settings.axis);
                if !matches!((&ahead, &refreshed), (Some(old), Some(new)) if old.same(new)) {
                    last_sample = None;
                }
                ahead = refreshed;
                if active && let Some((due, filter)) = next_sync && Instant::now() >= due {
                    // Correct drift between the device's stream clock and
                    // the timeline the points were planned on.
                    let now = Instant::now();
                    let current = now.saturating_duration_since(device_zero).as_millis() as u64;
                    api.hsp_sync(current, clock.at(now), filter).await?;
                    next_sync = Some((now + SYNC_LATER, 0.5));
                }
                if pending.is_empty() {
                    continue;
                }
                if !active && speed_limit.is_some() && pending.len() == 1 {
                    // A cap below the point grid's resolution may require
                    // more than one sampling period before the first move.
                    continue;
                }
                let remote_time = device.current_time.max(0) as u64;
                let played = Instant::now().saturating_duration_since(device_zero);
                let deadline =
                    ((played + clock.delivery_margin()).as_millis() as u64).max(remote_time);
                if active && (device.play_state != 1 || pending[0].t <= deadline
                    || device.last_point_time.is_some_and(|tail| tail <= deadline))
                {
                    return Err(HandyError::BufferExpired);
                }
                if let Some(append) = Append::plan(&device, &pending)? {
                    let state = if !active && speed_limit.is_some() {
                        // An atomic Play+Add with no server-time override
                        // starts at the confirmed t=0 point on the device.
                        if append.count() < 2 {
                            return Err(HandyError::Movement);
                        }
                        device_zero = Instant::now() + clock.one_way();
                        api.hsp_start_anchored(&append).await?
                    } else {
                        if pending[0].t <= deadline {
                            return Err(HandyError::BufferExpired);
                        }
                        api.hsp_append(&append).await?
                    };
                    append.validate_reply(&device, &state)?;
                    let count = append.count();
                    device = state;
                    pending.drain(..count);
                    report.send_modify(|feedback| feedback.commands += 1);
                    if !active {
                        if restart_required(&configuration, settings) || stop.is_cancelled()
                            || playback.axis_speed_limit(settings.axis) != speed_limit
                        {
                            return Ok(());
                        }
                        if speed_limit.is_none() {
                            device = device.confirm(api.hsp_start(clock.at(origin)).await?)?;
                        }
                        if device.play_state != 1 {
                            return Err(HandyError::BufferExpired);
                        }
                        active = true;
                        next_sync = Some((Instant::now() + SYNC_FIRST, 0.9));
                    }
                } else {
                    device = device.confirm(api.hsp_state().await?)?;
                }
            },
            _ = samples.tick() => {
                let now = Instant::now();
                let observed = playback.clock();
                if media.moved(observed, now) {
                    // Points already queued on the device continue the old
                    // position or keep moving after a pause.
                    return Ok(());
                }
                let time = (now.saturating_duration_since(origin) + lead).as_millis() as u64;
                // Scripts are read at the media time when the point plays,
                // so the device stays in step with the video. Other sources
                // can only be sampled as they are now and arrive `lead` late.
                let delay = lead + device_zero.saturating_duration_since(origin);
                let script = ahead
                    .as_ref()
                    .and_then(|ahead| Some((ahead, ahead.sample(observed, delay)?)));
                let value = if let Some((ahead, (position, value))) = script {
                    if let Some(previous) = last_sample {
                        let sample = (position, time);
                        push_corners(&mut pending, &mut planner, ahead, previous, sample, speed_limit)?;
                    }
                    last_sample = Some((position, time));
                    value
                } else {
                    last_sample = None;
                    let Some(value) = playback.axis_value(settings.axis) else {
                        continue;
                    };
                    value
                };
                push(&mut pending, &mut planner, value, time, speed_limit)?;
            },
        }
    }
}

/// Queues a linear script's keyframes between two script samples, each
/// given as a script position and stream time, at the stream time where
/// playback reaches the keyframe.
fn push_corners(
    pending: &mut Vec<Point>,
    planner: &mut PointPlanner,
    ahead: &ScriptAhead,
    (from, at): (f64, u64),
    (to, time): (f64, u64),
    limit: Option<f64>,
) -> Result<(), HandyError> {
    let span = time.saturating_sub(at) as f64;
    for (corner, value) in ahead.corners(from, to) {
        let stamp = (at as f64 + (corner - from) / (to - from) * span).round() as u64;
        if stamp > at && stamp < time {
            push(pending, planner, value, stamp, limit)?;
        }
    }
    Ok(())
}

fn push(
    pending: &mut Vec<Point>,
    planner: &mut PointPlanner,
    value: f64,
    time: u64,
    limit: Option<f64>,
) -> Result<(), HandyError> {
    let Some(point) = planner.next(value, time, limit) else {
        return Ok(());
    };
    if pending.len() == LOCAL_POINTS {
        return Err(HandyError::BufferExpired);
    }
    pending.push(point);
    Ok(())
}

/// Detects seeks, pauses and rate changes in the media clock.
struct MediaWatch {
    clock: PlaybackClock,
    at: Instant,
}

impl MediaWatch {
    fn new(clock: PlaybackClock, at: Instant) -> Self {
        Self { clock, at }
    }

    fn moved(&mut self, clock: PlaybackClock, at: Instant) -> bool {
        let previous = std::mem::replace(self, Self { clock, at });
        let last = previous.clock;
        if clock.playing != last.playing
            || clock.speed.to_bits() != last.speed.to_bits()
            || clock.global_offset.to_bits() != last.global_offset.to_bits()
        {
            return true;
        }
        let rate = if last.playing { last.speed } else { 0.0 };
        let expected =
            last.position + at.saturating_duration_since(previous.at).as_secs_f64() * rate;
        (clock.position - expected).abs() > SEEK_THRESHOLD
    }
}

/// An axis whose output is its script alone, so that later values can be
/// read before playback reaches them.
struct ScriptAhead {
    frames: Arc<Keyframes>,
    transform: Transform,
    interpolation: Interpolation,
    offset: f64,
}

impl ScriptAhead {
    fn new(snapshot: &PlaybackSnapshot, axis: AxisId) -> Option<Self> {
        let axis = snapshot.axis(axis)?;
        let settings = &axis.settings;
        let provider =
            settings.selected_motion_provider.is_some() && !settings.bypass_motion_provider;
        // Motion providers, smart limits and homing inside the script change
        // the output in ways only the live value reflects.
        if settings.bypass_script
            || provider
            || settings.smart_limit_input_axis.is_some()
            || (settings.auto_home_enabled && settings.auto_home_inside_script)
            || !settings.offset.is_finite()
        {
            return None;
        }
        let frames = axis.script.as_deref()?.keyframes.clone()?;
        (frames.len() >= 2).then(|| Self {
            frames,
            transform: Transform::from_axis(axis),
            interpolation: settings.interpolation,
            offset: settings.offset,
        })
    }

    fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.frames, &other.frames)
            && self.transform == other.transform
            && self.interpolation == other.interpolation
            && self.offset.to_bits() == other.offset.to_bits()
    }

    /// The script position and output value `delay` after the observed
    /// media position, or `None` where the live value must be used.
    fn sample(&self, clock: PlaybackClock, delay: Duration) -> Option<(f64, f64)> {
        let rate = if clock.playing { clock.speed } else { 0.0 };
        let now = clock.position - clock.global_offset - self.offset;
        let position = now + delay.as_secs_f64() * rate;
        let first = self.frames.first()?;
        let last = self.frames.last()?;
        if !position.is_finite() || position < first.position {
            return None;
        }
        if position >= last.position {
            // Hold the end until playback reaches it. The live value then
            // follows, including any automatic homing.
            return (now < last.position).then(|| (position, self.transform.apply(last.value)));
        }
        let index = self
            .frames
            .index_before(position)
            .clamp(0, self.frames.len() as isize - 2) as usize;
        let value = self
            .frames
            .interpolate(index, position, self.interpolation)?;
        value
            .is_finite()
            .then(|| (position, self.transform.apply(value)))
    }

    /// Keyframes strictly between two script positions. The device moves in
    /// straight lines between points, so a linear script's corners are sent
    /// exactly rather than cut by the sampling grid.
    fn corners(&self, from: f64, to: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
        let start = if self.interpolation == Interpolation::Linear && from < to {
            self.frames.index_after(from)
        } else {
            self.frames.len()
        };
        self.frames[start..]
            .iter()
            .take_while(move |frame| frame.position < to)
            .filter(move |frame| frame.position > from && frame.value.is_finite())
            .map(|frame| (frame.position, self.transform.apply(frame.value)))
    }
}

fn keeps_stream(current: MotionSettings, next: MotionSettings) -> bool {
    current.axis == next.axis && current.interval == next.interval && next.range.enabled
}

fn restart_required(
    configuration: &watch::Receiver<MotionSettings>,
    current: MotionSettings,
) -> bool {
    match configuration.has_changed() {
        Ok(false) => false,
        Ok(true) => !keeps_stream(current, *configuration.borrow()),
        Err(_) => true,
    }
}

fn grid(range: AxisOutputSettings) -> Option<(f64, f64)> {
    let minimum = (range.minimum * 100.0).ceil();
    let maximum = (range.maximum * 100.0).floor();
    (minimum <= maximum).then_some((minimum, maximum))
}

struct PointPlanner {
    range: AxisOutputSettings,
    previous: Option<Point>,
}

impl PointPlanner {
    fn new(
        range: AxisOutputSettings,
        position: f64,
        limit: Option<f64>,
    ) -> Result<Self, HandyError> {
        let (minimum, maximum) = grid(range).ok_or(HandyError::Movement)?;
        let mut previous = None;
        if limit.is_some() {
            // The slider reports a continuous position, often between grid
            // steps or outside a narrowed range. Start the limited approach
            // from the nearest point the stream can address.
            if !position.is_finite() {
                return Err(HandyError::Movement);
            }
            let point = (position * 100.0).round().clamp(minimum, maximum);
            previous = Some(Point {
                t: 0,
                x: point as u8,
            });
        }
        Ok(Self { range, previous })
    }

    /// Map later points into `range`. A speed limit still bounds travel from
    /// the previous point, so a narrowed range is approached gradually.
    fn set_range(&mut self, range: AxisOutputSettings) -> bool {
        let valid = grid(range).is_some();
        if valid {
            self.range = range;
        }
        valid
    }

    fn next(&mut self, value: f64, timestamp: u64, limit: Option<f64>) -> Option<Point> {
        if !value.is_finite()
            || self
                .previous
                .is_some_and(|previous| timestamp <= previous.t)
        {
            return None;
        }
        let minimum = self.range.minimum;
        let maximum = self.range.maximum;
        let value = math::lerp(minimum, maximum, value.clamp(0.0, 1.0));
        let previous = self.previous;
        let mut lower = minimum * 100.0;
        let mut upper = maximum * 100.0;
        if let Some(limit) = limit {
            if !limit.is_finite() || limit < 0.0 {
                return None;
            }
            let previous = previous?;
            let from = f64::from(previous.x);
            let since = previous.t;
            let distance = limit * (maximum - minimum) * (timestamp - since) as f64 / 10.0;
            lower = lower.max(from - distance);
            upper = upper.min(from + distance);
            if distance < 1.0 {
                return None;
            }
        }
        let lower = lower.ceil();
        let upper = upper.floor();
        if lower > upper {
            return None;
        }
        let point = Point {
            t: timestamp,
            x: (value * 100.0).round().clamp(lower, upper) as u8,
        };
        self.previous = Some(point);
        Some(point)
    }
}

#[cfg(test)]
mod tests {
    use rfp_core::keyframes::Keyframe;
    use serde_json::{Value, json};

    use super::{super::test_peer, *};

    async fn eventually(
        requests: &test_peer::Requests,
        found: impl Fn(&[(String, Value)]) -> bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let waited = tokio::time::timeout(Duration::from_secs(5), async {
            while !found(&test_peer::recorded(requests)) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await;
        waited.map_err(|_| format!("missing request in {:?}", test_peer::recorded(requests)))?;
        Ok(())
    }

    #[tokio::test]
    async fn range_changes_remap_the_running_stream_without_halting()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut points = 0_u64;
        let mut last = None;
        let mut play_state = 0;
        let (api, requests, server) = test_peer::serve(move |request, body| {
            let state = |points: u64, last: Option<u64>, play_state: u8| {
                json!({"result": {
                    "points": points, "max_points": 4000, "current_point": 0,
                    "current_time": 0, "stream_id": 7,
                    "tail_point_stream_index": points.checked_sub(1),
                    "first_point_time": last.map(|_| 0), "last_point_time": last,
                    "play_state": play_state
                }})
            };
            match request {
                "GET /servertime" => json!({"server_time": 1_000_000}),
                "GET /slider/state" => json!({"result": {"position": 0.5}}),
                "PUT /hsp/add" => {
                    let appended = body["points"].as_array().cloned().unwrap_or_default();
                    points += appended.len() as u64;
                    last = appended.last().and_then(|point| point["t"].as_u64());
                    state(points, last, play_state)
                }
                "PUT /hsp/play" => {
                    play_state = 1;
                    state(points, last, play_state)
                }
                "PUT /hsp/setup" | "GET /hsp/state" => state(points, last, play_state),
                _ => json!({"result": body}),
            }
        })
        .await?;
        let owner = test_peer::playback()?;
        let settings = MotionSettings {
            axis: AxisId::STROKE,
            range: AxisOutputSettings {
                enabled: true,
                minimum: 0.2,
                maximum: 0.8,
            },
            interval: Duration::from_millis(50),
        };
        let (configure, configuration) = watch::channel(settings);
        let stop = CancellationToken::new();
        let worker = tokio::spawn({
            let playback = owner.client();
            let stop = stop.clone();
            async move {
                let (report, _) = watch::channel(Feedback::default());
                run(&api, playback, configuration, &report, &stop).await
            }
        });
        let added = |requests: &[(String, Value)], x: u64| {
            requests.iter().any(|(request, body)| {
                request == "PUT /hsp/add"
                    && body["points"]
                        .as_array()
                        .is_some_and(|points| points.iter().any(|point| point["x"] == x))
            })
        };
        eventually(&requests, |requests| {
            requests
                .iter()
                .any(|(request, _)| request == "PUT /hsp/play")
        })
        .await?;
        configure.send_modify(|settings| {
            settings.range.minimum = 0.0;
            settings.range.maximum = 0.4;
        });
        // The resting midpoint maps to 50 before the change and 20 after it.
        eventually(&requests, |requests| added(requests, 20)).await?;
        stop.cancel();
        worker.await??;
        server.abort();

        let requests = test_peer::recorded(&requests);
        assert!(added(&requests, 50));
        let control: Vec<_> = requests
            .iter()
            .map(|(request, _)| request.as_str())
            .filter(|request| {
                !matches!(
                    *request,
                    "PUT /hsp/add" | "GET /hsp/state" | "PUT /hsp/synctime"
                )
            })
            .collect();
        assert_eq!(
            control,
            [
                "GET /servertime",
                "GET /servertime",
                "GET /servertime",
                "GET /servertime",
                "GET /servertime",
                "GET /servertime",
                "PUT /hsp/setup",
                "GET /slider/state",
                "PUT /hsp/play",
                "PUT /hsp/stop",
                "PUT /mode2",
            ]
        );
        Ok(())
    }

    #[test]
    fn slow_speed_can_progress_on_integer_grid_without_leaving_range() -> Result<(), HandyError> {
        let range = AxisOutputSettings {
            enabled: true,
            minimum: 0.2,
            maximum: 0.8,
        };
        let fractional = PointPlanner::new(range, 0.4062, Some(0.1))?;
        assert_eq!(fractional.previous, Some(Point { x: 41, t: 0 }));
        let below = PointPlanner::new(range, 0.1, Some(0.1))?;
        assert_eq!(below.previous, Some(Point { x: 20, t: 0 }));
        assert!(PointPlanner::new(range, f64::NAN, Some(0.1)).is_err());
        let mut points = PointPlanner::new(range, 0.4, Some(0.1))?;
        assert_eq!(points.previous, Some(Point { x: 40, t: 0 }));
        assert_eq!(
            points.next(1.0, 1200, Some(0.1)),
            Some(Point { x: 47, t: 1200 })
        );
        assert_eq!(points.next(1.0, 1220, Some(0.1)), None);
        assert_eq!(
            points.next(1.0, 1400, Some(0.1)),
            Some(Point { x: 48, t: 1400 })
        );
        assert_eq!(
            points.next(0.0, 20_000, Some(0.1)),
            Some(Point { x: 20, t: 20_000 })
        );
        Ok(())
    }

    fn script(interpolation: Interpolation) -> ScriptAhead {
        ScriptAhead {
            frames: Arc::new(Keyframes::from_frames([
                Keyframe::new(1.0, 0.0),
                Keyframe::new(2.0, 1.0),
                Keyframe::new(3.0, 0.0),
            ])),
            transform: Transform {
                default: 0.5,
                scale: 1.0,
                invert: false,
            },
            interpolation,
            offset: 0.0,
        }
    }

    fn media(position: f64) -> PlaybackClock {
        PlaybackClock {
            position,
            duration: 10.0,
            playing: true,
            speed: 1.0,
            global_offset: 0.0,
        }
    }

    fn close(actual: Option<(f64, f64)>, expected: (f64, f64)) -> bool {
        actual.is_some_and(|(position, value)| {
            (position - expected.0).abs() < 1e-9 && (value - expected.1).abs() < 1e-9
        })
    }

    #[test]
    fn scripts_are_read_where_playback_will_be_when_the_point_plays() {
        let ahead = script(Interpolation::Linear);
        let delay = Duration::from_millis(500);
        assert!(close(ahead.sample(media(1.0), delay), (1.5, 0.5)));
        let fast = PlaybackClock {
            speed: 2.0,
            ..media(1.0)
        };
        assert!(close(ahead.sample(fast, delay), (2.0, 1.0)));
        let paused = PlaybackClock {
            playing: false,
            ..media(1.25)
        };
        assert!(close(ahead.sample(paused, delay), (1.25, 0.25)));
        let shifted = PlaybackClock {
            global_offset: 0.25,
            ..media(1.0)
        };
        assert!(close(ahead.sample(shifted, delay), (1.25, 0.25)));
        let mut late = script(Interpolation::Linear);
        late.offset = -0.5;
        assert!(close(late.sample(media(1.0), delay), (2.0, 1.0)));
        let mut inverted = script(Interpolation::Linear);
        inverted.transform.invert = true;
        assert!(close(inverted.sample(media(1.0), delay), (1.5, 0.5)));
        assert!(close(inverted.sample(media(1.5), delay), (2.0, 0.0)));
    }

    #[test]
    fn script_edges_fall_back_to_the_live_value() {
        let ahead = script(Interpolation::Linear);
        let delay = Duration::from_millis(500);
        // Before the script, the live value still leads to its start.
        assert_eq!(ahead.sample(media(0.0), delay), None);
        assert!(close(ahead.sample(media(0.5), delay), (1.0, 0.0)));
        // Near the end, hold the last point until playback reaches it.
        assert!(close(ahead.sample(media(2.8), delay), (3.3, 0.0)));
        assert_eq!(ahead.sample(media(3.2), delay), None);
        assert_eq!(ahead.sample(media(f64::NAN), delay), None);
    }

    #[test]
    fn linear_corners_are_sent_exactly() {
        let ahead = script(Interpolation::Linear);
        assert_eq!(ahead.corners(1.5, 2.5).collect::<Vec<_>>(), [(2.0, 1.0)]);
        assert_eq!(
            ahead.corners(0.0, 4.0).collect::<Vec<_>>(),
            [(1.0, 0.0), (2.0, 1.0), (3.0, 0.0)]
        );
        assert_eq!(ahead.corners(2.0, 2.5).count(), 0);
        assert_eq!(ahead.corners(2.5, 1.5).count(), 0);
        assert_eq!(script(Interpolation::Pchip).corners(1.5, 2.5).count(), 0);
    }

    #[test]
    fn seeks_pauses_and_rate_changes_rebuild_the_stream() {
        let start = Instant::now();
        let mut watch = MediaWatch::new(media(1.0), start);
        let later = start + Duration::from_millis(500);
        assert!(!watch.moved(media(1.5), later));
        let later = later + Duration::from_millis(500);
        assert!(watch.moved(media(4.0), later));
        let paused = PlaybackClock {
            playing: false,
            ..media(4.0)
        };
        assert!(watch.moved(paused, later));
        // A paused position holds still until a seek.
        assert!(!watch.moved(paused, later + Duration::from_secs(5)));
        assert!(watch.moved(
            PlaybackClock {
                position: 1.0,
                ..paused
            },
            later + Duration::from_secs(6)
        ));
        let mut watch = MediaWatch::new(media(1.0), start);
        assert!(watch.moved(
            PlaybackClock {
                speed: 1.5,
                ..media(1.0)
            },
            start
        ));
        let mut idle = MediaWatch::new(
            PlaybackClock {
                playing: false,
                ..media(f64::NAN)
            },
            start,
        );
        assert!(!idle.moved(
            PlaybackClock {
                playing: false,
                ..media(f64::NAN)
            },
            later
        ));
    }

    #[tokio::test]
    async fn scripted_points_play_when_the_video_reaches_them()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut points = 0_u64;
        let mut last = None;
        let mut play_state = 0;
        let (api, requests, server) = test_peer::serve(move |request, body| {
            let state = |points: u64, last: Option<u64>, play_state: u8| {
                json!({"result": {
                    "points": points, "max_points": 4000, "current_point": 0,
                    "current_time": 0, "stream_id": 7,
                    "tail_point_stream_index": points.checked_sub(1),
                    "first_point_time": last.map(|_| 0), "last_point_time": last,
                    "play_state": play_state
                }})
            };
            match request {
                "GET /servertime" => json!({"server_time": 1_000_000}),
                "GET /slider/state" => json!({"result": {"position": 0.5}}),
                "PUT /hsp/add" => {
                    let appended = body["points"].as_array().cloned().unwrap_or_default();
                    points += appended.len() as u64;
                    last = appended.last().and_then(|point| point["t"].as_u64());
                    state(points, last, play_state)
                }
                "PUT /hsp/play" => {
                    play_state = 1;
                    state(points, last, play_state)
                }
                "PUT /hsp/setup" | "GET /hsp/state" => state(points, last, play_state),
                _ => json!({"result": body}),
            }
        })
        .await?;
        let started = Instant::now();
        let owner = test_peer::scripted(0.5)?;
        let settings = MotionSettings {
            axis: AxisId::STROKE,
            range: AxisOutputSettings {
                enabled: true,
                minimum: 0.2,
                maximum: 0.8,
            },
            interval: Duration::from_millis(50),
        };
        let (_configure, configuration) = watch::channel(settings);
        let stop = CancellationToken::new();
        let worker = tokio::spawn({
            let playback = owner.client();
            let stop = stop.clone();
            async move {
                let (report, _) = watch::channel(Feedback::default());
                run(&api, playback, configuration, &report, &stop).await
            }
        });
        let peak = |requests: &[(String, Value)]| {
            requests
                .iter()
                .filter(|(request, _)| request == "PUT /hsp/add")
                .flat_map(|(_, body)| body["points"].as_array().cloned().unwrap_or_default())
                .find(|point| point["x"] == 80)
                .and_then(|point| point["t"].as_u64())
        };
        eventually(&requests, |requests| peak(requests).is_some()).await?;
        // The peak was read ahead and sent before the video reached it.
        assert!(started.elapsed() < Duration::from_millis(1400));
        stop.cancel();
        worker.await??;
        server.abort();
        let requests = test_peer::recorded(&requests);
        let peak = peak(&requests).ok_or("missing peak")?;
        // The video reaches the peak 1.5 s after it started, slightly less
        // after the stream's origin. Sampling the live value would put it
        // one lead time later, at 2.7 s or more.
        assert!((1300..=1500).contains(&peak), "peak at {peak} ms");
        Ok(())
    }
}
