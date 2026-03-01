use std::io;

use rfp_core::{math, output::AxisOutputSettings, playback::PolledMove};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::playback::{PlaybackAction, PlaybackClient, PlaybackStatus};

use super::{Api, Feedback, HandyError, MotionSettings, cleanup};

pub(super) async fn run(
    api: &Api,
    playback: PlaybackClient<io::Error>,
    configuration: watch::Receiver<MotionSettings>,
    report: &watch::Sender<Feedback>,
    stop: &CancellationToken,
) -> Result<(), HandyError> {
    let mut device = HdspDevice {
        api,
        armed: false,
        commanded: None,
    };
    let result = device.motion(playback, configuration, report, stop).await;
    cleanup(result, device.disarm().await)
}

struct HdspDevice<'a> {
    api: &'a Api,
    armed: bool,
    // The reply confirms receipt but does not report actuator position.
    commanded: Option<f64>,
}

impl HdspDevice<'_> {
    async fn arm(&mut self) -> Result<(), HandyError> {
        // The mode may already have changed if its HTTP acknowledgment is lost.
        self.armed = true;
        self.api.enter_hdsp().await
    }

    async fn disarm(&mut self) -> Result<(), HandyError> {
        if self.armed {
            self.api.idle().await?;
            self.armed = false;
            self.commanded = None;
        }
        Ok(())
    }

    async fn motion(
        &mut self,
        playback: PlaybackClient<io::Error>,
        mut configuration: watch::Receiver<MotionSettings>,
        report: &watch::Sender<Feedback>,
        stop: &CancellationToken,
    ) -> Result<(), HandyError> {
        let mut status = playback.subscribe_status();
        let mut events = playback.subscribe_polled();
        let mut settings = *configuration.borrow_and_update();
        if settings.range.enabled && !stop.is_cancelled() {
            self.arm().await?;
        }
        if stop.is_cancelled() {
            return Ok(());
        }
        events.discard_pending();
        if self.armed {
            let synchronization = playback
                .queue(PlaybackAction::Sync {
                    axes: Some(vec![settings.axis]),
                })
                .map_err(|_| HandyError::Playback)?;
            tokio::select! {
                biased;
                () = stop.cancelled() => return Ok(()),
                result = synchronization.wait() => result.map_err(|_| HandyError::Playback)?,
            }
        }
        report.send_modify(|state| state.connected = true);
        loop {
            if !matches!(playback.status(), PlaybackStatus::Running) {
                return Err(HandyError::Playback);
            }
            tokio::select! {
                biased;
                () = stop.cancelled() => return Ok(()),
                changed = status.next() => {
                    changed.map_err(|_| HandyError::Playback)?;
                },
                changed = configuration.changed() => {
                    if changed.is_err() {
                        return Ok(());
                    }
                    let previous = settings;
                    settings = *configuration.borrow_and_update();
                    // A new range only changes how later moves are mapped.
                    // Keep the device in HDSP mode, as upstream does.
                    if previous.range.enabled != settings.range.enabled {
                        self.disarm().await?;
                        if settings.range.enabled && !stop.is_cancelled() {
                            self.arm().await?;
                        }
                    }
                    if previous.axis != settings.axis {
                        events.discard_pending();
                    }
                }
                changed = events.changed() => {
                    changed.map_err(|_| HandyError::Playback)?;
                    while let Some(event) = events.take() {
                        if !self.armed || event.axis != settings.axis || !events.is_current(event)
                            || stop.is_cancelled() || configuration.has_changed().unwrap_or(true)
                        {
                            continue;
                        }
                        if let Some((target, duration)) =
                            plan(event.movement, settings.range, self.commanded)
                        {
                            // Retire after this bounded request resolves so Idle
                            // follows any already-admitted movement on the wire.
                            self.api.hdsp_move(target, duration).await?;
                            self.commanded = Some(target);
                            report.send_modify(|state| state.commands += 1);
                        }
                    }
                }
            }
        }
    }
}

fn plan(
    motion: PolledMove,
    range: AxisOutputSettings,
    commanded: Option<f64>,
) -> Option<(f64, u32)> {
    let target = math::lerp(motion.source_position, motion.target, motion.speed_scale);
    let millis = (motion.duration * 1000.0 + 0.75).floor();
    if !range.enabled
        || motion.speed_scale <= 0.0
        || !target.is_finite()
        || !(1.0..=f64::from(u32::MAX)).contains(&millis)
    {
        return None;
    }
    let mut lower = range.minimum;
    let mut upper = range.maximum;
    let target = math::lerp(lower, upper, target.clamp(0.0, 1.0));
    if let Some(limit) = motion.speed_limit {
        if !limit.is_finite() || limit < 0.0 {
            return None;
        }
        // Shorten the move in its own direction, as upstream does. Start from
        // the last admitted target, or from the script position before one.
        let origin = commanded
            .unwrap_or_else(|| math::lerp(lower, upper, motion.source_position.clamp(0.0, 1.0)));
        if !origin.is_finite() {
            return None;
        }
        let origin = origin.max(lower).min(upper);
        let distance = limit * (upper - lower) * millis / 1000.0;
        lower = lower.max(origin - distance);
        upper = upper.min(origin + distance);
    }
    (lower <= upper).then(|| (target.clamp(lower, upper), millis as u32))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rfp_core::axis::AxisId;
    use serde_json::json;

    use super::{super::test_peer, *};

    #[tokio::test]
    async fn range_changes_keep_the_device_in_hdsp_mode() -> Result<(), Box<dyn std::error::Error>>
    {
        let (api, requests, server) = test_peer::serve(|_, body| json!({"result": body})).await?;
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
        let (report, mut feedback) = watch::channel(Feedback::default());
        let stop = CancellationToken::new();
        let worker = tokio::spawn({
            let playback = owner.client();
            let stop = stop.clone();
            async move { run(&api, playback, configuration, &report, &stop).await }
        });
        tokio::time::timeout(
            Duration::from_secs(5),
            feedback.wait_for(|state| state.connected),
        )
        .await??;
        for maximum in [0.7, 0.6, 0.5] {
            configure.send_modify(|settings| settings.range.maximum = maximum);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
        stop.cancel();
        worker.await??;
        server.abort();
        assert_eq!(
            test_peer::recorded(&requests),
            [
                ("PUT /mode2".to_owned(), json!({"mode": 2})),
                ("PUT /mode2".to_owned(), json!({"mode": 7})),
            ]
        );
        Ok(())
    }

    #[test]
    fn planner_shortens_speed_limited_moves_toward_their_target() -> Result<(), &'static str> {
        let range = AxisOutputSettings {
            minimum: 0.2,
            maximum: 0.8,
            enabled: true,
        };
        let motion = PolledMove {
            target: 1.0,
            duration: 2.0,
            source_position: 0.0,
            speed_limit: Some(0.5),
            speed_scale: 1.0,
            arrival_velocity: None,
            rest: [false; 2],
            homing: false,
        };
        assert_eq!(plan(motion, range, None), Some((0.8, 2000)));
        // A cap below half the stroke slows the move instead of dropping it.
        let (target, duration) = plan(
            PolledMove {
                duration: 1.0,
                ..motion
            },
            range,
            None,
        )
        .ok_or("a capped move must still advance")?;
        assert_eq!(duration, 1000);
        assert!((target - 0.5).abs() < 1e-12);
        let (target, _) = plan(
            PolledMove {
                target: 0.0,
                duration: 0.5,
                source_position: 1.0,
                ..motion
            },
            range,
            Some(0.7),
        )
        .ok_or("a downward capped move must start at the last target")?;
        assert!((target - 0.55).abs() < 1e-12);
        assert!(
            plan(
                motion,
                AxisOutputSettings {
                    enabled: false,
                    ..range
                },
                None
            )
            .is_none()
        );
        assert_eq!(
            plan(
                PolledMove {
                    speed_limit: None,
                    ..motion
                },
                range,
                Some(0.2)
            ),
            Some((0.8, 2000)),
        );
        Ok(())
    }
}
