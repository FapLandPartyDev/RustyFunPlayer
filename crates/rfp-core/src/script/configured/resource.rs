//! Convert the configured immutable model in the original reader's evaluation
//! order. Each resource owns new collections while retaining model string
//! identities, even when multiple axes reference the same action list.

use std::sync::Arc;

use super::{Model, Object, ObjectId, Record, Value};
use crate::{
    axis::AxisId,
    keyframes::{Keyframe, Keyframes},
    script::{Bookmark, Bookmarks, Chapter, Chapters, Origin, ReadError, Resource, Script},
    text::ClrString,
    time::TimeSpan,
};

/// A successful empty multi-axis map is distinct from a failed read. Resource
/// construction still runs before filtering axes, including when L0 is absent.
pub fn build_resources(
    model: &Model,
    root: Option<ObjectId>,
    axes: &[AxisId],
    origin: Origin,
) -> Result<Script, ReadError> {
    let root = root.ok_or(ReadError::Resource("null script"))?;
    let fields = record(model, &Value::Object(root), Record::Script)?;
    let actions = list(model, &fields[0], Record::Action)?;
    let script_axes = list(model, &fields[1], Record::Axis)?;
    let metadata = &fields[2];
    let has_actions = !actions.is_empty();
    if !has_actions && script_axes.is_empty() {
        return Err(ReadError::Empty);
    }
    let root_resource = resource(model, actions, metadata, &origin)?;
    if script_axes.is_empty() {
        return Ok(Script::Single(root_resource));
    }

    let mut resources = Vec::with_capacity(script_axes.len() + 1);
    if has_actions && axes.contains(&AxisId::STROKE) {
        resources.push((AxisId::STROKE, root_resource));
    }
    for axis in script_axes {
        let fields = record(model, axis, Record::Axis)?;
        // FrozenDictionary's null-key check occurs before lookup, even when
        // none of the configured axes could otherwise match this resource.
        let id = text(&fields[0])?.ok_or(ReadError::Resource("null axis id"))?;
        let Some(id) = id.as_str().and_then(|text| text.parse::<AxisId>().ok()) else {
            continue;
        };
        if !axes.contains(&id) {
            continue;
        }
        let item = resource(
            model,
            list(model, &fields[1], Record::Action)?,
            metadata,
            &origin,
        )?;
        match resources.iter_mut().find(|(axis, _)| *axis == id) {
            Some((_, resource)) => *resource = item,
            None => resources.push((id, item)),
        }
    }
    Ok(Script::Multi { origin, resources })
}

fn resource(
    model: &Model,
    actions: &[Value],
    metadata: &Value,
    origin: &Origin,
) -> Result<Resource, ReadError> {
    let mut result = Resource {
        origin: origin.clone(),
        keyframes: keyframes(model, actions)?,
        ..Resource::default()
    };
    if !matches!(metadata, Value::Null) {
        let fields = record(model, metadata, Record::Metadata)?;
        result.chapters = chapters(model, list(model, &fields[0], Record::Chapter)?)?;
        result.bookmarks = bookmarks(model, list(model, &fields[1], Record::Bookmark)?)?;
    }
    Ok(result)
}

fn keyframes(model: &Model, actions: &[Value]) -> Result<Option<Arc<Keyframes>>, ReadError> {
    if actions.is_empty() {
        return Ok(None);
    }
    let mut frames = Vec::with_capacity(actions.len());
    for action in actions {
        let fields = record(model, action, Record::Action)?;
        let position = double(&fields[0])? / 1000.0;
        if position < 0.0 {
            continue;
        }
        frames.push(Keyframe::new(
            position,
            (double(&fields[1])? / 100.0).clamp(0.0, 1.0),
        ));
    }
    Ok(Some(Arc::new(Keyframes::from_insertions(frames))))
}

fn chapters(model: &Model, items: &[Value]) -> Result<Option<Arc<Chapters>>, ReadError> {
    if items.is_empty() {
        return Ok(None);
    }
    let mut chapters = Chapters::with_capacity(items.len());
    for item in items {
        let fields = record(model, item, Record::Chapter)?;
        let start = span(&fields[1])?;
        if start.ticks() >= 0 {
            chapters.add(Chapter {
                name: text(&fields[0])?.cloned(),
                start: start.seconds(),
                end: span(&fields[2])?.seconds(),
            });
        }
    }
    Ok(Some(Arc::new(chapters)))
}

fn bookmarks(model: &Model, items: &[Value]) -> Result<Option<Arc<Bookmarks>>, ReadError> {
    if items.is_empty() {
        return Ok(None);
    }
    let mut bookmarks = Bookmarks::with_capacity(items.len());
    for item in items {
        let fields = record(model, item, Record::Bookmark)?;
        let time = span(&fields[1])?;
        if time.ticks() >= 0 {
            bookmarks.add(Bookmark {
                name: text(&fields[0])?.cloned(),
                position: time.seconds(),
            });
        }
    }
    Ok(Some(Arc::new(bookmarks)))
}

fn record<'a>(model: &'a Model, value: &Value, expected: Record) -> Result<&'a [Value], ReadError> {
    if let Value::Object(id) = value
        && let Some(Object::Record { kind, fields }) = model.object(*id)
        && *kind == expected
    {
        return Ok(fields);
    }
    Err(ReadError::Resource("null or incompatible record"))
}

fn list<'a>(model: &'a Model, value: &Value, expected: Record) -> Result<&'a [Value], ReadError> {
    if matches!(value, Value::Null) {
        return Ok(&[]);
    }
    if let Value::Object(id) = value
        && let Some(Object::List { item, values }) = model.object(*id)
        && *item == expected
    {
        return Ok(values);
    }
    Err(ReadError::Resource("incompatible collection"))
}

fn text(value: &Value) -> Result<Option<&ClrString>, ReadError> {
    match value {
        Value::Null => Ok(None),
        Value::Text(text) => Ok(Some(text)),
        _ => Err(ReadError::Resource("incompatible string")),
    }
}

fn double(value: &Value) -> Result<f64, ReadError> {
    match value {
        Value::Double(value) => Ok(*value),
        _ => Err(ReadError::Resource("incompatible double")),
    }
}

fn span(value: &Value) -> Result<TimeSpan, ReadError> {
    match value {
        Value::Span(value) => Ok(*value),
        _ => Err(ReadError::Resource("incompatible TimeSpan")),
    }
}
