//! Original mpv event interpretation, separate from transport and snapshot coalescing.

use std::{borrow::Cow, sync::Arc};

use rfp_core::{
    number,
    time::{TimeSpan, TimeSpanError},
};
use serde_json::Value;

use crate::sources::media::MediaEvent;

#[derive(Debug, Default)]
pub struct PropertyDecoder {
    next_position_is_seek: bool,
    live_playing: Option<bool>,
    live_speed: Option<f64>,
    restore_playing: Option<bool>,
    restore_speed: Option<f64>,
}

impl PropertyDecoder {
    pub(super) fn decode_live(
        &mut self,
        document: &Value,
        had_media: bool,
    ) -> Result<[Option<MediaEvent>; 3], TimeSpanError> {
        // A real mpv observer omits `data` when its path becomes unavailable.
        // The first empty notification is idle; a later one ends active media.
        let event = if had_media
            && document.get("event").and_then(Value::as_str) == Some("property-change")
            && document.get("name").and_then(Value::as_str) == Some("path")
            && document.get("data").is_none()
        {
            Some(MediaEvent::Reset)
        } else {
            self.decode(document)?
        };
        match event.as_ref() {
            Some(MediaEvent::Reset) => {
                self.next_position_is_seek = false;
                // Our idle reset clears media and stops motion. mpv retains
                // session controls and only sends a new observation on change.
                self.restore_playing = self.live_playing.filter(|playing| *playing);
                self.restore_speed = self.live_speed.filter(|speed| *speed != 1.0);
            }
            Some(MediaEvent::Path(_)) => {
                return Ok([
                    event,
                    self.restore_speed.take().map(MediaEvent::Speed),
                    self.restore_playing.take().map(MediaEvent::Playing),
                ]);
            }
            Some(MediaEvent::Playing(playing)) => {
                self.live_playing = Some(*playing);
                self.restore_playing = None;
            }
            Some(MediaEvent::Speed(speed)) => {
                self.live_speed = Some(*speed);
                self.restore_speed = None;
            }
            _ => {}
        }
        Ok([event, None, None])
    }

    /// Invalid properties leave a pending seek untouched. Repeated valid updates
    /// still produce events; a presentation snapshot may coalesce them separately.
    pub fn decode(&mut self, document: &Value) -> Result<Option<MediaEvent>, TimeSpanError> {
        let Some(kind) = document.get("event").and_then(text) else {
            return Ok(None);
        };
        if kind.eq_ignore_ascii_case("seek") {
            self.next_position_is_seek = true;
            return Ok(None);
        }
        if !kind.eq_ignore_ascii_case("property-change") {
            return Ok(None);
        }
        let Some(name) = document.get("name").and_then(text) else {
            return Ok(None);
        };
        let Some(data) = document.get("data") else {
            return Ok(None);
        };
        Ok(match name.as_ref() {
            "path" => Some(match text(data).filter(|value| !value.trim().is_empty()) {
                Some(path) => MediaEvent::Path(Arc::from(path.as_ref())),
                None => MediaEvent::Reset,
            }),
            "pause" => {
                text(data).map(|value| MediaEvent::Playing(!value.eq_ignore_ascii_case("yes")))
            }
            "duration" => match numeric(data).filter(|value| *value >= 0.0) {
                Some(value) => Some(MediaEvent::Duration(TimeSpan::from_seconds(value)?)),
                None => None,
            },
            "time-pos" => match numeric(data).filter(|value| *value >= 0.0) {
                Some(value) => {
                    let time = TimeSpan::from_seconds(value)?;
                    let force_seek = self.next_position_is_seek;
                    self.next_position_is_seek = false;
                    Some(MediaEvent::Position { time, force_seek })
                }
                None => None,
            },
            "speed" => numeric(data)
                .filter(|value| *value > 0.0)
                .map(MediaEvent::Speed),
            _ => None,
        })
    }
}

fn numeric(value: &Value) -> Option<f64> {
    match value {
        Value::Number(value) => value.as_f64(),
        Value::String(value) => number::parse_float(value),
        _ => None,
    }
}

fn text(value: &Value) -> Option<Cow<'_, str>> {
    match value {
        Value::String(value) => Some(Cow::Borrowed(value)),
        Value::Number(value) => Some(Cow::Owned(match (value.as_i64(), value.as_u64()) {
            (Some(value), _) => value.to_string(),
            (_, Some(value)) => value.to_string(),
            _ => number::display_float(value.as_f64()?).to_string(),
        })),
        Value::Bool(value) => Some(Cow::Borrowed(if *value { "True" } else { "False" })),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn native_observations_while_idle_supersede_replayed_controls() -> Result<(), TimeSpanError> {
        let mut decoder = PropertyDecoder::default();
        let property = |name, data| json!({"event": "property-change", "name": name, "data": data});
        decoder.decode_live(&property("pause", json!("no")), true)?;
        decoder.decode_live(&property("speed", json!(1.5)), true)?;
        assert_eq!(
            decoder.decode_live(&json!({"event":"property-change", "name":"path"}), true)?,
            [Some(MediaEvent::Reset), None, None]
        );
        decoder.decode_live(&property("pause", json!("yes")), false)?;
        decoder.decode_live(&property("speed", json!(2.0)), false)?;
        let next = property("path", json!("next.mp4"));
        let path = MediaEvent::Path(Arc::from("next.mp4"));
        assert_eq!(
            decoder.decode_live(&next, false)?,
            [Some(path.clone()), None, None]
        );
        decoder.decode_live(&json!({"event":"property-change","name":"path"}), true)?;
        assert_eq!(
            decoder.decode_live(&next, false)?,
            [Some(path), Some(MediaEvent::Speed(2.0)), None]
        );
        Ok(())
    }
}
