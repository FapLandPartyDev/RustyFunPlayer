use std::{
    io::{self, Read},
    sync::Arc,
};

use crate::{
    axis::AxisId,
    keyframes::{Keyframe, Keyframes},
};

use super::{
    Bookmark, Bookmarks, Chapter, Chapters, Resource, Script, number,
    raw::{RawAction, RawMetadata, RawScript},
};

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("script input failed: {0}")]
    Input(#[from] io::Error),
    #[error("invalid funscript: {0}")]
    Syntax(String),
    #[error("the script contains no actions or axes")]
    Empty,
    #[error("invalid script resource: {0}")]
    Resource(&'static str),
}

/// Read the configured axes only, preserving dictionary order and last-axis replacement.
pub fn read_funscript(text: &str, axes: &[AxisId]) -> Result<Script, ReadError> {
    let raw: RawScript =
        super::json::from_str(text).map_err(|error| ReadError::Syntax(error.to_string()))?;
    let has_actions = raw
        .actions
        .as_ref()
        .is_some_and(|actions| !actions.is_empty());
    let channels = raw.channels.map(|channels| channels.0).unwrap_or_default();
    // Funscript 2.0 may name the root actions' channel; an unknown name stays on stroke.
    let root_axis = raw
        .channel
        .0
        .as_deref()
        .and_then(channel_axis)
        .unwrap_or(AxisId::STROKE);
    let has_axes = raw.axes.as_ref().is_some_and(|axes| !axes.is_empty())
        || !channels.is_empty()
        || root_axis != AxisId::STROKE;
    if !has_actions && !has_axes {
        return Err(ReadError::Empty);
    }
    let (chapters, bookmarks) = metadata(raw.metadata)?;
    let resource = Resource {
        keyframes: keyframes(raw.actions)?,
        chapters,
        bookmarks,
        ..Resource::default()
    };
    if !has_axes {
        return Ok(Script::Single(resource));
    }
    let Resource {
        keyframes: root_frames,
        chapters,
        bookmarks,
        ..
    } = resource;
    let mut resources =
        Vec::with_capacity(raw.axes.as_ref().map_or(0, Vec::len) + channels.len() + 1);
    if has_actions && axes.contains(&root_axis) {
        resources.push((
            root_axis,
            Resource {
                keyframes: root_frames,
                chapters: chapters.clone(),
                bookmarks: bookmarks.clone(),
                ..Resource::default()
            },
        ));
    }
    for axis in raw.axes.into_iter().flatten() {
        let axis = axis.ok_or(ReadError::Resource("null axis"))?;
        let id = axis.id.0.ok_or(ReadError::Resource("missing axis id"))?;
        let Ok(id) = id.parse() else { continue };
        if !axes.contains(&id) {
            continue;
        }
        let item = Resource {
            keyframes: keyframes(axis.actions)?,
            chapters: chapters.clone(),
            bookmarks: bookmarks.clone(),
            ..Resource::default()
        };
        match resources.iter_mut().find(|(axis, _)| *axis == id) {
            Some((_, resource)) => *resource = item,
            None => resources.push((id, item)),
        }
    }
    // Funscript 2.0: a stroke-only device keeps the root actions over its stroke channel.
    let keep_root = has_actions && axes.iter().all(|axis| *axis == root_axis);
    for (name, channel) in channels {
        let Some(id) = channel_axis(&name) else {
            continue;
        };
        if !axes.contains(&id) || (keep_root && id == root_axis) {
            continue;
        }
        let channel = channel.ok_or(ReadError::Resource("null channel"))?;
        let item = Resource {
            keyframes: keyframes(channel.actions)?,
            chapters: chapters.clone(),
            bookmarks: bookmarks.clone(),
            ..Resource::default()
        };
        match resources.iter_mut().find(|(axis, _)| *axis == id) {
            Some((_, resource)) => *resource = item,
            None => resources.push((id, item)),
        }
    }
    Ok(Script::Multi {
        origin: super::Origin::default(),
        resources,
    })
}

/// Funscript 2.0 channel names, or a plain axis identifier used as the channel key.
fn channel_axis(name: &str) -> Option<AxisId> {
    const CHANNELS: [(&str, &str); 7] = [
        ("stroke", "L0"),
        ("surge", "L1"),
        ("sway", "L2"),
        ("twist", "R0"),
        ("roll", "R1"),
        ("pitch", "R2"),
        ("suck", "A1"),
    ];
    CHANNELS
        .iter()
        .find(|(channel, _)| channel.eq_ignore_ascii_case(name))
        .map_or(name, |(_, axis)| axis)
        .parse()
        .ok()
}

/// CSV timestamps are already seconds, unlike funscript's milliseconds.
pub fn read_csv(text: &str) -> Result<Script, ReadError> {
    // StringReader.ReadLine recognizes bare CR as well as LF and CRLF.
    csv_resource(text.split(['\r', '\n']).filter_map(csv_line).collect())
}

/// Consume CSV using the original BOM, ReadLine and byte-read boundaries.
/// Stream close errors belong to the owning adapter, outside reader recovery.
pub fn read_csv_stream(stream: impl Read) -> Result<Script, ReadError> {
    let mut reader = super::text_reader::TextReader::new(stream);
    let mut frames = Vec::new();
    while let Some(line) = reader.read_line()? {
        frames.extend(csv_line(&String::from_utf16_lossy(&line)));
    }
    csv_resource(frames)
}

fn csv_line(line: &str) -> Option<Keyframe> {
    let mut fields = line.split(';');
    let (Some(position), Some(value), None) = (fields.next(), fields.next(), fields.next()) else {
        return None;
    };
    let position = number::parse(position, number::Style::Csv)?;
    let value = number::parse(value, number::Style::Csv)?;
    if position < 0.0 {
        return None;
    }
    Some(Keyframe::new(position, value.clamp(0.0, 1.0)))
}

fn csv_resource(frames: Vec<Keyframe>) -> Result<Script, ReadError> {
    if frames.is_empty() {
        return Err(ReadError::Empty);
    }
    Ok(Script::Single(Resource {
        keyframes: Some(Arc::new(Keyframes::from_insertions(frames))),
        ..Resource::default()
    }))
}

fn keyframes(actions: Option<Vec<Option<RawAction>>>) -> Result<Option<Arc<Keyframes>>, ReadError> {
    let Some(actions) = actions.filter(|items| !items.is_empty()) else {
        return Ok(None);
    };
    let mut frames = Vec::with_capacity(actions.len());
    for action in actions {
        let action = action.ok_or(ReadError::Resource("null action"))?;
        let position = action.at.0 / 1000.0;
        if position < 0.0 {
            continue;
        }
        frames.push(Keyframe::new(
            position,
            (action.pos.0 / 100.0).clamp(0.0, 1.0),
        ));
    }
    Ok(Some(Arc::new(Keyframes::from_insertions(frames))))
}

type Metadata = (
    Option<std::sync::Arc<Chapters>>,
    Option<std::sync::Arc<Bookmarks>>,
);

fn metadata(raw: Option<RawMetadata>) -> Result<Metadata, ReadError> {
    let Some(raw) = raw else {
        return Ok((None, None));
    };
    let chapters = raw
        .chapters
        .filter(|items| !items.is_empty())
        .map(|items| {
            let mut chapters = Chapters::with_capacity(items.len());
            for item in items {
                let item = item.ok_or(ReadError::Resource("null chapter"))?;
                if item.start.0 < 0 {
                    continue;
                }
                chapters.add(Chapter {
                    name: item.name.0.map(crate::text::ClrString::from),
                    start: item.start.seconds(),
                    end: item.end.seconds(),
                });
            }
            Ok::<_, ReadError>(Arc::new(chapters))
        })
        .transpose()?;
    let bookmarks = raw
        .bookmarks
        .filter(|items| !items.is_empty())
        .map(|items| {
            let mut bookmarks = Bookmarks::with_capacity(items.len());
            for item in items {
                let item = item.ok_or(ReadError::Resource("null bookmark"))?;
                if item.time.0 < 0 {
                    continue;
                }
                let position = item.time.seconds();
                bookmarks.add(Bookmark {
                    name: item.name.0.map(crate::text::ClrString::from),
                    position,
                });
            }
            Ok::<_, ReadError>(Arc::new(bookmarks))
        })
        .transpose()?;
    Ok((chapters, bookmarks))
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn axis(id: &str) -> AxisId {
        id.parse().unwrap_or(AxisId::STROKE)
    }

    /// First keyframe value per axis, in resource order.
    fn first_values(script: &Script) -> Vec<(AxisId, Option<f64>)> {
        let Script::Multi { resources, .. } = script else {
            return Vec::new();
        };
        resources
            .iter()
            .map(|(axis, resource)| {
                let value = resource
                    .keyframes
                    .as_ref()
                    .and_then(|frames| frames.first());
                (*axis, value.map(|frame| frame.value))
            })
            .collect()
    }

    const V2: &str = r#"{
        "version": "2.0",
        "actions": [{"at": 0, "pos": 10}],
        "channels": {
            "stroke": {"actions": [{"at": 0, "pos": 20}]},
            "roll": {"actions": [{"at": 0, "pos": 30}]},
            "Pitch": {"actions": [{"at": 0, "pos": 40}]},
            "suck": {"actions": [{"at": 0, "pos": 50}]},
            "R0": {"actions": [{"at": 0, "pos": 60}]},
            "unknown": {"actions": [{"at": 0, "pos": 70}]}
        }
    }"#;

    #[test]
    fn funscript_2_channels_map_to_axes() -> TestResult {
        let axes = ["L0", "R0", "R1", "R2", "A1"].map(axis);
        let script = read_funscript(V2, &axes)?;
        assert_eq!(
            first_values(&script),
            [
                (AxisId::STROKE, Some(0.2)),
                (axis("R1"), Some(0.3)),
                (axis("R2"), Some(0.4)),
                (axis("A1"), Some(0.5)),
                (axis("R0"), Some(0.6)),
            ]
        );
        Ok(())
    }

    #[test]
    fn funscript_2_stroke_only_device_prefers_root_actions() -> TestResult {
        let script = read_funscript(V2, &[AxisId::STROKE])?;
        assert_eq!(first_values(&script), [(AxisId::STROKE, Some(0.1))]);
        Ok(())
    }

    #[test]
    fn funscript_2_without_root_actions_uses_channels() -> TestResult {
        let text = r#"{"version":"2.0","channels":{"stroke":{"actions":[{"at":0,"pos":20}]}}}"#;
        let script = read_funscript(text, &[AxisId::STROKE])?;
        assert_eq!(first_values(&script), [(AxisId::STROKE, Some(0.2))]);
        Ok(())
    }

    #[test]
    fn root_channel_hint_moves_root_actions() -> TestResult {
        let text = r#"{"channel":"roll","actions":[{"at":0,"pos":30}]}"#;
        let script = read_funscript(text, &[AxisId::STROKE, axis("R1")])?;
        assert_eq!(first_values(&script), [(axis("R1"), Some(0.3))]);
        Ok(())
    }

    #[test]
    fn empty_channels_without_actions_are_empty() {
        assert!(matches!(
            read_funscript(r#"{"channels":{}}"#, &[AxisId::STROKE]),
            Err(ReadError::Empty)
        ));
    }
}
