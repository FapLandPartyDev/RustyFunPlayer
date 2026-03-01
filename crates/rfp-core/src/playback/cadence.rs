//! Update-thread notification and loop cadence from public 1.32.1 (MIT, Yoooi).
//! The owner supplies elapsed time and dispatches effects in their original order.

use crate::time::{TimeSpan, TimeSpanError};

use super::Engine;

const UI_INTERVAL: f64 = 1.0 / 60.0;
const LOOP_INTERVAL: f64 = 1.0 / 10.0;
/// Original sleep after a tick while playing or while any axis value changed.
pub const ACTIVE_SLEEP_MS: u64 = 2;
/// Original sleep after an unchanged tick while paused.
pub const IDLE_SLEEP_MS: u64 = 10;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CadenceEvent {
    /// Queue a UI callback; it reads visibility and current values when run.
    RefreshUi,
    Seek(TimeSpan),
}

#[derive(Debug, thiserror::Error)]
pub enum CadenceError<E> {
    #[error("media seek has reversed clamp bounds")]
    ReversedSeekBounds,
    #[error(transparent)]
    MediaTime(#[from] TimeSpanError),
    #[error("update observer failed: {0}")]
    Observer(E),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UpdateCadence {
    ui_time: f64,
    loop_time: f64,
}

impl UpdateCadence {
    /// Call after a successful engine tick. Due timers reset to zero, discarding
    /// overshoot. Dispatch failures retain earlier timer changes and effects.
    /// Observers may reenter the engine before the loop check and sleep choice.
    pub fn after_tick<E>(
        &mut self,
        elapsed: f64,
        engine: &mut Engine,
        dirty: bool,
        mut emit: impl FnMut(&mut Engine, CadenceEvent) -> Result<(), E>,
    ) -> Result<u64, CadenceError<E>> {
        self.ui_time += elapsed;
        if self.ui_time >= UI_INTERVAL || self.ui_time.is_nan() {
            self.ui_time = 0.0;
            emit(engine, CadenceEvent::RefreshUi).map_err(CadenceError::Observer)?;
        }
        self.loop_time += elapsed;
        if self.loop_time >= LOOP_INTERVAL || self.loop_time.is_nan() {
            self.loop_time = 0.0;
            if let Some(start) = engine.media_loop.repeat_target(engine.media_position)
                && engine.media_duration.is_finite()
                && start.is_finite()
            {
                if engine.media_duration < 0.0 {
                    return Err(CadenceError::ReversedSeekBounds);
                }
                let target = start.clamp(0.0, engine.media_duration);
                let time = TimeSpan::from_seconds(target)?;
                // Wait for a real position below B before repeating. In
                // particular, a player's rounded paused position may be at B
                // after a seek to A when both fall in one decoder packet.
                engine.media_loop.wait_for_restart();
                emit(engine, CadenceEvent::Seek(time)).map_err(CadenceError::Observer)?;
            }
        }
        Ok(if engine.playing || dirty {
            ACTIVE_SLEEP_MS
        } else {
            IDLE_SLEEP_MS
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_loop_seek_until_the_peer_reports_a_restart() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut engine = Engine::new([])?;
        engine.media_duration = 30.0;
        let mut cadence = UpdateCadence::default();
        let mut seeks = Vec::new();
        let mut tick = |engine: &mut Engine| {
            cadence.after_tick(0.11, engine, false, |_, event| {
                if let CadenceEvent::Seek(time) = event {
                    seeks.push(time);
                }
                Ok::<_, std::io::Error>(())
            })
        };
        let target = TimeSpan::from_seconds(6.0)?;
        assert_eq!(engine.set_media_loop(6.0, 6.01)?, Some(target));
        engine.media_position_changed(6.02, true)?;
        tick(&mut engine)?;
        tick(&mut engine)?;
        // An unflagged sample at the end of the old cycle is not the seek reply.
        engine.media_position_changed(6.009, false)?;
        engine.media_position_changed(6.02, false)?;
        tick(&mut engine)?;
        engine.media_position_changed(6.0, true)?;
        engine.media_position_changed(6.02, true)?;
        tick(&mut engine)?;
        tick(&mut engine)?;
        assert_eq!(seeks, [target]);
        Ok(())
    }

    #[test]
    fn a_paused_subsecond_restart_updates_the_clock_without_a_second_seek()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut engine = Engine::new([])?;
        engine.media_duration = 30.0;
        engine.media_position_changed(6.5, false)?;
        assert_eq!(
            engine.set_media_loop(6.0, 6.5)?,
            Some(TimeSpan::from_seconds(6.0)?)
        );
        assert_eq!(
            engine.media_position_changed(6.0, false)?,
            super::super::PositionUpdate::Seek,
        );
        assert_eq!(engine.media_position, 6.0);
        UpdateCadence::default().after_tick(0.11, &mut engine, false, |_, event| {
            assert_eq!(event, CadenceEvent::RefreshUi);
            Ok::<_, std::io::Error>(())
        })?;
        Ok(())
    }
}
