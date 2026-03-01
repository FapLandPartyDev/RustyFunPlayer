//! Configured creator/reference/recovery witnesses. Date parsing is explicitly
//! disabled here; runtime culture and complete resource building are separate.

use rfp_core::{
    script::{
        configured::{
            Deserializer, MetadataFormatter, Model, ModelError, Object, ObjectId, Options, Value,
        },
        json_reader::{DateParser, Reader, Value as TokenValue},
        json_state::ReaderState,
        text_reader::TextReader,
    },
    text::ClrString,
};
use std::error::Error;

#[derive(Debug)]
struct NoDates;
impl DateParser for NoDates {
    type Date = ();
    type Error = std::convert::Infallible;
    fn parse(&mut self, _: &ClrString, _: usize) -> Result<Option<()>, Self::Error> {
        Ok(None)
    }
}

#[derive(Debug)]
struct Invariant;
impl MetadataFormatter<()> for Invariant {
    type Error = std::convert::Infallible;
    fn format(&mut self, value: &TokenValue<()>) -> Result<Option<ClrString>, Self::Error> {
        Ok(match value {
            TokenValue::None => None,
            TokenValue::Text(text) | TokenValue::BigInteger(text) => Some(text.clone()),
            TokenValue::Integer(value) => Some(ClrString::from(value.to_string())),
            TokenValue::Float(value) => Some(ClrString::from(
                rfp_core::number::display_float(*value).to_string(),
            )),
            TokenValue::Boolean(value) => {
                Some(ClrString::from(if *value { "True" } else { "False" }))
            }
            TokenValue::Date(()) => panic!("date conversion is disabled for these fixtures"),
        })
    }
}

fn parse(text: &str, trace: bool) -> Result<(Option<ObjectId>, Model), ModelError> {
    let reader = Reader::new(
        TextReader::new(text.as_bytes()),
        ReaderState::default(),
        NoDates,
    );
    let mut parser = Deserializer::new(
        reader,
        Invariant,
        Options {
            trace,
            ..Options::default()
        },
    );
    let root = parser.deserialize()?;
    Ok((root, parser.into_parts().1))
}

fn field(model: &Model, object: ObjectId, index: usize) -> Result<ObjectId, Box<dyn Error>> {
    match model.object(object) {
        Some(Object::Record { fields, .. }) => match fields.get(index) {
            Some(Value::Object(id)) => Ok(*id),
            _ => Err("field is not an object reference".into()),
        },
        _ => Err("node is not a record".into()),
    }
}

fn list(model: &Model, object: ObjectId) -> Result<&[Value], Box<dyn Error>> {
    match model.object(object) {
        Some(Object::List { values, .. }) => Ok(values),
        _ => Err("node is not a list".into()),
    }
}

#[test]
fn valid_duplicates_overwrite_slots_but_an_earlier_null_discards_the_whole_action()
-> Result<(), Box<dyn Error>> {
    let (root, model) = parse(
        r#"{"actions":[{"at":null,"at":8,"pos":9},{"at":1,"At":2,"pos":3}]}"#,
        false,
    )?;
    let actions = list(&model, field(&model, root.ok_or("missing root")?, 0)?)?;
    assert_eq!(actions.len(), 1);
    let Value::Object(action) = actions[0] else {
        return Err("expected action".into());
    };
    let Some(Object::Record { fields, .. }) = model.object(action) else {
        return Err("missing action record".into());
    };
    assert!(matches!(fields[0],Value::Double(value) if value.to_bits() == 2.0_f64.to_bits()));
    assert!(matches!(fields[1],Value::Double(value) if value.to_bits() == 3.0_f64.to_bits()));
    Ok(())
}

#[test]
fn equal_records_keep_distinct_ids_and_references_preserve_identity() -> Result<(), Box<dyn Error>>
{
    let (root, model) = parse(
        r#"{"actions":[{"$id":"a"},{"$id":"b"},{"$ref":"b"}]}"#,
        false,
    )?;
    let actions = list(&model, field(&model, root.ok_or("missing root")?, 0)?)?;
    let [
        Value::Object(first),
        Value::Object(second),
        Value::Object(reference),
    ] = actions
    else {
        return Err("expected three object references".into());
    };
    assert_ne!(first, second);
    assert_eq!(second, reference);
    Ok(())
}

#[test]
fn values_wrappers_share_lists_and_register_before_populating() -> Result<(), Box<dyn Error>> {
    let (root, model) = parse(
        r#"{"actions":{"$id":"list","$values":[{}]},"axes":[{"id":"R0","actions":{"$ref":"list"}}]}"#,
        false,
    )?;
    let root = root.ok_or("missing root")?;
    let actions = field(&model, root, 0)?;
    let axes = list(&model, field(&model, root, 1)?)?;
    let [Value::Object(axis)] = axes else {
        return Err("expected one axis".into());
    };
    assert_eq!(actions, field(&model, *axis, 1)?);
    assert!(matches!(
        parse(
            r#"{"actions":{"$id":"list","$values":[{"$ref":"list"}]}}"#,
            false
        ),
        Err(ModelError::Argument)
    ));
    Ok(())
}

#[test]
fn comments_stop_leading_metadata_and_id_values_are_not_recursively_skipped()
-> Result<(), Box<dyn Error>> {
    assert!(matches!(
        parse(r#"{"$type":null,"actions":[{}]}"#, false),
        Err(ModelError::NullReference)
    ));
    let (root, model) = parse(r#"{/*comment*/"$type":null,"actions":[{}]}"#, false)?;
    assert_eq!(
        list(&model, field(&model, root.ok_or("missing root")?, 0)?)?.len(),
        1
    );
    let (root, model) = parse(r#"{"$id":{"actions":[{}]}}"#, false)?;
    assert_eq!(
        list(&model, field(&model, root.ok_or("missing root")?, 0)?)?.len(),
        1
    );
    Ok(())
}

#[test]
fn trace_changes_unknown_references_and_recovery_after_failed_typed_reads()
-> Result<(), Box<dyn Error>> {
    let unknown = r#"{"actions":[{}],"metadata":{"$ref":"missing"}}"#;
    assert!(parse(unknown, false)?.0.is_some());
    assert!(matches!(
        parse(unknown, true),
        Err(ModelError::NullReference)
    ));
    let bad_action = r#"{"actions":[{"at":"x","pos":2},{"pos":3}]}"#;
    let (root, model) = parse(bad_action, false)?;
    assert_eq!(
        list(&model, field(&model, root.ok_or("missing root")?, 0)?)?.len(),
        1
    );
    assert!(parse(bad_action, true)?.0.is_none());
    assert!(parse("{actions:[{},", false)?.0.is_some());
    assert!(parse("{actions:[{},", true)?.0.is_none());
    Ok(())
}

#[test]
fn a_completed_root_does_not_parse_additional_content() -> Result<(), Box<dyn Error>> {
    assert!(
        parse(r#"{"actions":[{}]}?/*unterminated"#, false)?
            .0
            .is_some()
    );
    Ok(())
}

#[test]
fn empty_constructor_in_unknown_metadata_fails_the_shipped_release_reader()
-> Result<(), Box<dyn Error>> {
    use rfp_core::{
        axis::AxisId,
        script::{Origin, ReadError, configured::ConfiguredError},
    };
    let text = r#"{"actions":[{}],"metadata":{"title":new ()}}"#;
    let reader = Reader::new(
        TextReader::new(text.as_bytes()),
        ReaderState::default(),
        NoDates,
    );
    let mut parser = Deserializer::new(reader, Invariant, Options::default());
    assert!(matches!(
        parser.deserialize_resources(&AxisId::SR6, Origin::default()),
        Err(ConfiguredError::Resource(ReadError::Resource(
            "null script"
        )))
    ));
    assert!(!parser.diagnostics().is_empty());
    Ok(())
}

#[test]
fn resources_rebuild_collections_but_share_metadata_names_and_origin() -> Result<(), Box<dyn Error>>
{
    use rfp_core::{
        axis::AxisId,
        script::{Origin, Script, configured::build_resources},
    };
    use std::sync::Arc;

    let (root, model) = parse(
        r#"{
        "actions":{"$id":"frames","$values":[{"at":-0.0,"pos":-0.0}]},
        "axes":[{"id":"R0","actions":{"$ref":"frames"}}],
        "metadata":{"chapters":[{"name":"chapter","endTime":"00:01:00"}],
                    "bookmarks":[{"name":"bookmark"}]}}
    "#,
        false,
    )?;
    let name = ClrString::from_utf16(vec![0xd800]);
    let source = ClrString::from_utf16(vec![47, 0xdc00]);
    let origin = Origin {
        name: Some(name.clone()),
        source: Some(source.clone()),
    };
    let Script::Multi {
        origin: result_origin,
        resources,
    } = build_resources(&model, root, &AxisId::SR6, origin.clone())?
    else {
        return Err("expected multi-axis resources".into());
    };
    assert_eq!(result_origin, origin);
    let [(_, first), (_, second)] = resources.as_slice() else {
        return Err("expected two resources".into());
    };
    for resource in [first, second] {
        assert!(
            resource
                .origin
                .name
                .as_ref()
                .is_some_and(|value| value.ptr_eq(&name))
        );
        assert!(
            resource
                .origin
                .source
                .as_ref()
                .is_some_and(|value| value.ptr_eq(&source))
        );
        let frame = &resource.keyframes.as_ref().ok_or("missing keyframes")?[0];
        assert_eq!(frame.position.to_bits(), (-0.0_f64).to_bits());
        assert_eq!(frame.value.to_bits(), (-0.0_f64).to_bits());
    }
    assert!(!Arc::ptr_eq(
        first.keyframes.as_ref().ok_or("first frames")?,
        second.keyframes.as_ref().ok_or("second frames")?
    ));
    let chapters = (
        first.chapters.as_ref().ok_or("first chapters")?,
        second.chapters.as_ref().ok_or("second chapters")?,
    );
    assert!(!Arc::ptr_eq(chapters.0, chapters.1));
    assert!(
        chapters.0[0]
            .name
            .as_ref()
            .ok_or("first name")?
            .ptr_eq(chapters.1[0].name.as_ref().ok_or("second name")?)
    );
    let bookmarks = (
        first.bookmarks.as_ref().ok_or("first bookmarks")?,
        second.bookmarks.as_ref().ok_or("second bookmarks")?,
    );
    assert!(!Arc::ptr_eq(bookmarks.0, bookmarks.1));
    assert!(
        bookmarks.0[0]
            .name
            .as_ref()
            .ok_or("first name")?
            .ptr_eq(bookmarks.1[0].name.as_ref().ok_or("second name")?)
    );
    Ok(())
}

#[test]
fn resources_preserve_axis_order_and_distinguish_empty_maps_from_failures()
-> Result<(), Box<dyn Error>> {
    use rfp_core::{
        axis::AxisId,
        script::{Origin, Script, configured::build_resources},
    };
    let (root, model) = parse(
        r#"{"actions":[{}],"axes":[
        {"id":"R0","actions":[{"pos":10}]},
        {"id":"L0","actions":[{"pos":20}]},
        {"id":"R0","actions":[{"pos":30}]}]}"#,
        false,
    )?;
    let Script::Multi { resources, .. } =
        build_resources(&model, root, &AxisId::SR6, Origin::default())?
    else {
        return Err("expected multi-axis resources".into());
    };
    assert_eq!(
        resources.iter().map(|(axis, _)| *axis).collect::<Vec<_>>(),
        [AxisId::STROKE, "R0".parse()?]
    );
    assert_eq!(
        resources[0].1.keyframes.as_ref().ok_or("L0 frames")?[0]
            .value
            .to_bits(),
        0.2_f64.to_bits()
    );
    assert_eq!(
        resources[1].1.keyframes.as_ref().ok_or("R0 frames")?[0]
            .value
            .to_bits(),
        0.3_f64.to_bits()
    );

    let (root, model) = parse(r#"{"axes":[{"id":"unknown","actions":[null]}]}"#, false)?;
    let script = build_resources(&model, root, &AxisId::SR6, Origin::default())?;
    assert!(matches!(&script,Script::Multi {resources,..} if resources.is_empty()));
    assert!(!script.is_multi_axis());
    for text in [
        r#"{"actions":[null],"axes":[{"id":"unknown"}]}"#,
        r#"{"axes":[{"id":"unknown"}],"metadata":{"chapters":[null]}}"#,
        r#"{"axes":[{}]}"#,
        r#"{"axes":[null]}"#,
        "null",
        "{}",
    ] {
        let (root, model) = parse(text, false)?;
        assert!(
            build_resources(&model, root, &[], Origin::default()).is_err(),
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn literal_unpaired_names_survive_configured_resource_construction() -> Result<(), Box<dyn Error>> {
    use rfp_core::{
        axis::AxisId,
        script::{Origin, Script, configured::build_resources},
    };
    let units: Vec<_> = r#"{"actions":[{}],"metadata":{"bookmarks":[{"name":"$"}]}}"#
        .encode_utf16()
        .map(|unit| if unit == 36 { 0xd800 } else { unit })
        .collect();
    let reader = Reader::new(units.as_slice(), ReaderState::default(), NoDates);
    let mut parser = Deserializer::new(reader, Invariant, Options::default());
    let root = parser.deserialize()?;
    let model = parser.into_parts().1;
    let Script::Single(resource) = build_resources(&model, root, &AxisId::SR6, Origin::default())?
    else {
        return Err("expected single resource".into());
    };
    let name = resource.bookmarks.as_ref().ok_or("bookmarks")?[0]
        .name
        .as_ref()
        .ok_or("name")?;
    assert_eq!(name.utf16_units().collect::<Vec<_>>(), [0xd800]);
    assert!(name.as_str().is_none());
    Ok(())
}
