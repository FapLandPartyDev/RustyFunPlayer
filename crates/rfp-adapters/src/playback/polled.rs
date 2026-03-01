//! Connection-owned cursors over the latest unconsumed event for each axis.

use std::{
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
    thread,
    time::Duration,
};

use rfp_core::{
    axis::AxisId,
    playback::{Engine, EventKind, PolledMove, PolledSegment, PositionUpdate},
};
use tokio::sync::watch;

#[derive(Clone, Copy, Debug)]
pub struct PolledEvent {
    pub axis: AxisId,
    pub movement: PolledMove,
    index: usize,
    sequence: u64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Slot {
    sequence: u64,
    event: Option<PolledEvent>,
}

#[derive(Debug, Default)]
struct AxisPublication {
    count: u64,
    segment: Option<PolledSegment>,
}

#[derive(Clone, Copy, Debug)]
enum Clock {
    Engine,
    WaitingForSource,
    Observed(f64),
}

#[derive(Debug)]
pub(super) struct EventPublisher {
    current: watch::Sender<Vec<Slot>>,
    axes: Vec<AxisPublication>,
    clock: Clock,
    observation_pending: bool,
}

#[derive(Clone, Debug)]
pub(super) struct EventFeed(watch::Receiver<Vec<Slot>>);

impl EventPublisher {
    pub(super) fn new(engine: &Engine) -> (Self, EventFeed) {
        let axes = engine
            .axes()
            .iter()
            .map(|axis| AxisPublication {
                count: axis.state().event_count,
                segment: None,
            })
            .collect();
        let (current, receiver) = watch::channel(vec![Slot::default(); engine.axes().len()]);
        (
            Self {
                current,
                axes,
                clock: Clock::Engine,
                observation_pending: false,
            },
            EventFeed(receiver),
        )
    }

    pub(super) fn capture(&mut self, engine: &Engine) {
        if !std::mem::take(&mut self.observation_pending)
            && engine
                .axes()
                .iter()
                .zip(&self.axes)
                .all(|(axis, publication)| axis.state().event_count == publication.count)
        {
            return;
        }
        self.current.send_if_modified(|slots| {
            let mut modified = false;
            for (index, ((axis, publication), slot)) in engine
                .axes()
                .iter()
                .zip(&mut self.axes)
                .zip(slots)
                .enumerate()
            {
                let state = axis.state();
                let engine_event = state
                    .event
                    .filter(|_| state.event_count != publication.count);
                publication.count = state.event_count;
                let observed = match self.clock {
                    Clock::Observed(position) => engine.polled_segment(axis, position),
                    _ => None,
                };
                let home = engine_event.filter(|event| {
                    event.kind == EventKind::AutoHome
                        && (observed.is_none()
                            || !engine.playing
                            || axis.settings.auto_home_inside_script)
                });
                let movement = if let Some(event) = home {
                    publication.segment = observed;
                    engine.polled_move(axis, event)
                } else {
                    match self.clock {
                        Clock::Engine => {
                            let Some(event) = engine_event else { continue };
                            engine.polled_move(axis, event)
                        }
                        Clock::Observed(position) if publication.segment != observed => {
                            publication.segment = observed;
                            observed.and_then(|segment| {
                                engine.polled_segment_move(axis, segment, position)
                            })
                        }
                        _ => continue,
                    }
                };
                slot.sequence = slot.sequence.wrapping_add(1);
                slot.event = movement.map(|movement| PolledEvent {
                    axis: axis.id(),
                    movement,
                    index,
                    sequence: slot.sequence,
                });
                modified = true;
            }
            modified
        });
    }

    pub(super) fn observe_position(
        &mut self,
        engine: &Engine,
        position: f64,
        update: PositionUpdate,
        explicit: bool,
    ) {
        let previous = match self.clock {
            Clock::Observed(previous) => Some(previous),
            _ => None,
        };
        self.clock = Clock::Observed(position);
        self.observation_pending |= previous != Some(position) || explicit;
        if explicit || update == PositionUpdate::Initial {
            self.clear();
        } else if update == PositionUpdate::Seek
            && previous.is_some_and(|previous| (position - previous).abs() > 1.0)
        {
            // A discontinuity in the observations invalidates a pending
            // packet even when both positions are in the same long interval.
            self.clear_pending();
        } else if previous != Some(position) {
            // A slow output can still hold the prior event while the owner
            // processes the new sample. Withdraw expired moves before ticking,
            // while retaining an undelivered move inside its observed interval.
            self.current.send_if_modified(|slots| {
                let mut changed = false;
                for ((axis, publication), slot) in engine.axes().iter().zip(&self.axes).zip(slots) {
                    if publication.segment.is_some_and(|segment| {
                        !engine.polled_segment_contains(axis, segment, position)
                    }) {
                        changed |= slot.event.take().is_some();
                    }
                }
                changed
            });
        }
    }

    pub(super) fn reset_position(&mut self) {
        self.clock = Clock::WaitingForSource;
        self.clear();
    }

    /// Project every axis's current segment again at the next capture, from
    /// the last observed position, as when playback resumes.
    pub(super) fn reproject(&mut self) {
        self.clear();
        self.observation_pending = true;
    }

    pub(super) fn clear(&mut self) {
        for axis in &mut self.axes {
            axis.segment = None;
        }
        self.clear_pending();
    }

    pub(super) fn clear_axis_projection(&mut self, engine: &Engine, target: AxisId) {
        self.observation_pending = true;
        self.current.send_if_modified(|slots| {
            let mut changed = false;
            for ((axis, publication), slot) in engine.axes().iter().zip(&mut self.axes).zip(slots) {
                // The observed smart limiter also projects its input's script.
                if axis.id() == target || axis.settings.smart_limit_input_axis == Some(target) {
                    publication.segment = None;
                    changed |= slot.event.take().is_some();
                }
            }
            changed
        });
    }

    pub(super) fn clear_pending(&self) {
        self.current.send_if_modified(|slots| {
            let mut changed = false;
            for slot in slots {
                changed |= slot.event.take().is_some();
            }
            changed
        });
    }
}

impl EventFeed {
    pub(super) fn subscribe(&self) -> PolledEvents {
        let mut current = self.0.clone();
        // Registration starts empty. Later subscribers must never replay a
        // retained keyframe or homing event from a previous connection.
        let seen = current
            .borrow_and_update()
            .iter()
            .map(|slot| slot.sequence)
            .collect();
        PolledEvents { current, seen }
    }
}

#[derive(Debug)]
pub struct PolledEvents {
    current: watch::Receiver<Vec<Slot>>,
    seen: Vec<u64>,
}

impl PolledEvents {
    pub(crate) async fn changed(&mut self) -> Result<(), watch::error::RecvError> {
        self.current.changed().await
    }

    pub(crate) fn discard_pending(&mut self) {
        for (slot, seen) in self.current.borrow_and_update().iter().zip(&mut self.seen) {
            *seen = slot.sequence;
        }
    }

    pub fn take(&mut self) -> Option<PolledEvent> {
        let slots = self.current.borrow_and_update();
        for (slot, seen) in slots.iter().zip(&mut self.seen) {
            if slot.sequence != *seen {
                *seen = slot.sequence;
                if let Some(event) = slot.event {
                    return Some(event);
                }
            }
        }
        None
    }

    pub fn is_current(&self, event: PolledEvent) -> bool {
        self.current
            .borrow()
            .get(event.index)
            .and_then(|slot| slot.event)
            .is_some_and(|current| current.sequence == event.sequence && current.axis == event.axis)
    }

    /// Park the owning I/O thread. Publication and the worker's cancellation
    /// unpark it, while the deadline bounds idle transport/input checks.
    pub fn wait(
        &mut self,
        waker: &Waker,
        timeout: Duration,
    ) -> Result<(), watch::error::RecvError> {
        let mut next = pin!(self.current.changed());
        match next.as_mut().poll(&mut Context::from_waker(waker)) {
            Poll::Ready(result) => result,
            Poll::Pending => {
                thread::park_timeout(timeout);
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfp_core::{
        keyframes::{Keyframe, Keyframes},
        playback::{AxisEvent, AxisState, EngineError},
        script::Resource,
    };
    use std::{convert::Infallible, sync::Arc};

    fn publish(
        owner: &mut EventPublisher,
        engine: &mut Engine,
        id: AxisId,
        count: u64,
        span: [f64; 2],
        target: f64,
    ) -> Result<(), EngineError> {
        engine.initialize_axis_state(
            id,
            AxisState {
                event_count: count,
                event: Some(AxisEvent {
                    kind: EventKind::Script,
                    target,
                    duration: span[1] - span[0],
                    speed_limit: None,
                    from: Some(Keyframe::new(span[0], 0.5)),
                    to: Some(Keyframe::new(span[1], target)),
                }),
                ..AxisState::default()
            },
        )?;
        owner.capture(engine);
        Ok(())
    }

    #[test]
    fn slow_connections_coalesce_per_axis_and_new_connections_start_empty()
    -> Result<(), EngineError> {
        let [first, second, ..] = AxisId::SR6;
        let mut engine = Engine::new([(first, 0.5), (second, 0.5)])?;
        let (mut owner, view) = EventPublisher::new(&engine);
        let mut slow = view.subscribe();
        publish(&mut owner, &mut engine, first, 1, [0.0, 1.0], 0.25)?;
        publish(&mut owner, &mut engine, second, 1, [0.0, 1.0], 0.125)?;
        publish(&mut owner, &mut engine, first, 2, [0.0, 1.0], 0.75)?;
        assert!(view.subscribe().take().is_none());
        let accepted = slow.take().ok_or(EngineError::UnknownAxis(first))?;
        assert_eq!(accepted.axis, first);
        assert_eq!(accepted.movement.target, 0.75);
        assert_eq!(slow.take().map(|event| event.axis), Some(second));
        owner.clear();
        assert!(!slow.is_current(accepted));
        assert!(slow.take().is_none());
        Ok(())
    }

    #[test]
    fn clearing_one_axis_retires_its_packet_and_keeps_other_pending_moves()
    -> Result<(), EngineError> {
        let [first, second, dependent, ..] = AxisId::SR6;
        let mut engine = Engine::new([(first, 0.5), (second, 0.5), (dependent, 0.5)])?;
        engine
            .axis_mut(dependent)
            .ok_or(EngineError::UnknownAxis(dependent))?
            .settings
            .smart_limit_input_axis = Some(first);
        let (mut owner, feed) = EventPublisher::new(&engine);
        let mut slow = feed.subscribe();
        let mut active = feed.subscribe();
        publish(&mut owner, &mut engine, first, 1, [0.0, 1.0], 0.25)?;
        publish(&mut owner, &mut engine, second, 1, [0.0, 1.0], 0.75)?;
        publish(&mut owner, &mut engine, dependent, 1, [0.0, 1.0], 0.625)?;
        let first_packet = active.take().ok_or(EngineError::UnknownAxis(first))?;
        assert_eq!(active.take().map(|event| event.axis), Some(second));
        let dependent_packet = active.take().ok_or(EngineError::UnknownAxis(dependent))?;
        assert_eq!(dependent_packet.axis, dependent);
        owner.clear_axis_projection(&engine, first);
        assert!(!active.is_current(first_packet));
        assert!(!active.is_current(dependent_packet));
        let unaffected = slow.take().ok_or(EngineError::UnknownAxis(second))?;
        assert_eq!(unaffected.axis, second);
        assert!(slow.is_current(unaffected));
        assert!(slow.take().is_none());
        Ok(())
    }

    #[test]
    fn resuming_projects_the_current_segment_again_for_its_remaining_time()
    -> Result<(), Box<dyn std::error::Error>> {
        let id = AxisId::SR6[0];
        let mut engine = Engine::new([(id, 0.5)])?;
        engine.set_script(
            id,
            Some(Arc::new(Resource {
                keyframes: Some(Arc::new(Keyframes::from_frames([
                    Keyframe::new(0.0, 0.0),
                    Keyframe::new(8.0, 1.0),
                ]))),
                ..Resource::default()
            })),
            &mut |_, _| Ok::<_, Infallible>(()),
        )?;
        let (mut owner, view) = EventPublisher::new(&engine);
        let mut connection = view.subscribe();
        owner.observe_position(&engine, 6.0, PositionUpdate::Initial, false);
        owner.capture(&engine);
        let first = connection.take().ok_or("missing segment move")?;
        assert_eq!(first.movement.duration, 2.0);
        owner.capture(&engine);
        assert!(connection.take().is_none());
        // A device stopped mid-move gets the segment again on resume,
        // without waiting for another position report.
        owner.reproject();
        owner.capture(&engine);
        let resumed = connection.take().ok_or("missing resumed move")?;
        assert_eq!(resumed.movement.target, first.movement.target);
        assert_eq!(resumed.movement.duration, 2.0);
        Ok(())
    }

    #[test]
    fn waits_for_observed_segment_boundaries_without_replaying_a_clock_correction()
    -> Result<(), Box<dyn std::error::Error>> {
        let id = AxisId::SR6[0];
        let mut engine = Engine::new([(id, 0.5)])?;
        engine.global_offset = 0.25;
        engine
            .axis_mut(id)
            .ok_or(EngineError::UnknownAxis(id))?
            .settings
            .offset = 0.5;
        engine.set_script(
            id,
            Some(Arc::new(Resource {
                keyframes: Some(Arc::new(Keyframes::from_frames([
                    Keyframe::new(8.0, 0.5),
                    Keyframe::new(10.0, 0.325),
                    Keyframe::new(12.0, 0.625),
                ]))),
                ..Resource::default()
            })),
            &mut |_, _| Ok::<_, Infallible>(()),
        )?;
        let (mut owner, view) = EventPublisher::new(&engine);
        let mut connection = view.subscribe();
        let first = [8.0, 10.0];
        let next = [10.0, 12.0];

        owner.observe_position(&engine, 8.7, PositionUpdate::Initial, false);
        publish(&mut owner, &mut engine, id, 1, first, 0.325)?;
        assert!(connection.take().is_none());
        owner.observe_position(&engine, 8.8, PositionUpdate::Correction, false);
        owner.capture(&engine);
        let first_move = connection.take().ok_or("missing observed first move")?;
        assert_eq!(first_move.movement.target, 0.325);

        publish(&mut owner, &mut engine, id, 2, next, 0.625)?;
        assert!(connection.take().is_none());
        owner.observe_position(&engine, 9.1, PositionUpdate::Seek, false);
        assert!(connection.is_current(first_move));
        publish(&mut owner, &mut engine, id, 3, [30.0, 32.0], 0.125)?;
        assert!(connection.take().is_none());
        owner.observe_position(&engine, 10.45, PositionUpdate::Seek, false);
        assert!(!connection.is_current(first_move));
        owner.capture(&engine);
        assert!(connection.take().is_none());

        owner.observe_position(&engine, 10.8, PositionUpdate::Correction, false);
        assert!(!connection.is_current(first_move));
        owner.capture(&engine);
        assert_eq!(
            connection.take().map(|event| event.movement.target),
            Some(0.625)
        );

        owner.reset_position();
        publish(&mut owner, &mut engine, id, 4, next, 0.625)?;
        assert!(connection.take().is_none());
        owner.observe_position(&engine, 8.9, PositionUpdate::Seek, true);
        owner.capture(&engine);
        assert_eq!(
            connection.take().map(|event| event.movement.target),
            Some(0.325)
        );
        Ok(())
    }
}
