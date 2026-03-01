//! Original builder state, reference identity and native/URI branch outcomes.

use std::{cell::Cell, error::Error, sync::Arc};

use rfp_core::{
    media::{ResourceBuilder, ResourceInfo, UriLocation, path::PathFlavor},
    text::ClrString,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[test]
fn current_directory_is_lazy_and_relative_native_failures_propagate() -> Result<(), Box<dyn Error>>
{
    for (flavor, path) in [
        (PathFlavor::Unix, "/media/video.mkv"),
        (PathFlavor::Windows, r"C:\media\video.mkv"),
        (PathFlavor::Unix, "https://example.com/media/video.mkv"),
        (PathFlavor::Unix, "file:///media/video.mkv"),
    ] {
        let calls = Cell::new(0);
        let result = ResourceBuilder::<()>::new(Some(ClrString::from(path))).build_with_directory(
            flavor,
            || {
                calls.set(calls.get() + 1);
                Err::<ClrString, _>("deleted CWD")
            },
            &ClrString::from("-"),
            |_| panic!("absolute input must not query File.Exists: {path}"),
        );
        assert!(result.is_ok_and(|result| result.is_some()), "{path}");
        assert_eq!(calls.get(), 0, "{path}");
    }
    for path in [None, Some(""), Some("/"), Some("https://example.com/")] {
        let result = ResourceBuilder::<()>::new(path.map(ClrString::from)).build_with_directory(
            PathFlavor::Unix,
            || panic!("input without a filename must not read CWD"),
            &ClrString::from("-"),
            |_| panic!("input without a filename must not query File.Exists"),
        );
        assert!(matches!(result, Ok::<_, std::convert::Infallible>(None)));
    }
    let calls = Cell::new(0);
    let result = ResourceBuilder::<()>::new(Some(ClrString::from("folder/video.mkv")))
        .build_with_directory(
            PathFlavor::Unix,
            || {
                calls.set(calls.get() + 1);
                Err::<ClrString, _>("deleted CWD")
            },
            &ClrString::from("-"),
            |_| panic!("CWD failure precedes File.Exists"),
        );
    assert_eq!(result.err(), Some("deleted CWD"));
    assert_eq!(calls.get(), 1);
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Fixture {
    upstream: String,
    runtime: String,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Case {
    original: Option<Vec<u16>>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Step {
    kind: String,
    context: Option<i32>,
    count: usize,
    calls: Vec<Call>,
    error: Option<String>,
    effective: Option<Vec<u16>>,
    uri: Option<Parts>,
    result: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Call {
    input: Option<Vec<u16>>,
    output: Option<Vec<u16>>,
    same_input: bool,
    same_original: bool,
    throws: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Parts {
    is_file: bool,
    scheme: Vec<u16>,
    host: Vec<u16>,
    port: i32,
    local_path: Vec<u16>,
}

#[derive(Debug)]
struct Context(i32);

fn units(text: Option<&ClrString>) -> Option<Vec<u16>> {
    text.map(|text| text.utf16_units().collect())
}

fn snapshot(info: &ResourceInfo<Context>) -> Value {
    let fields = [
        info.original_path.as_ref(),
        info.modified_path.as_ref(),
        info.source.as_ref(),
        info.name.as_ref(),
        info.path(),
    ];
    let aliases = fields
        .iter()
        .flat_map(|left| {
            fields.iter().map(move |right| match (left, right) {
                (Some(left), Some(right)) => left.ptr_eq(right),
                (None, None) => true,
                _ => false,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "Type":info.path_type.raw(), "OriginalPath":units(info.original_path.as_ref()),
        "ModifiedPath":units(info.modified_path.as_ref()), "Source":units(info.source.as_ref()),
        "Name":units(info.name.as_ref()), "Context":info.context.as_ref().map(|context| context.0),
        "StringAliases":aliases,
    })
}

#[test]
fn original_builder_retains_modifier_identity_state_and_uri_branch_outcomes()
-> Result<(), Box<dyn Error>> {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-media-builder.json"
    ))?;
    assert_eq!(fixture.upstream, "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94");
    assert_eq!(fixture.runtime, "9.0.0");
    assert_eq!(fixture.cases.len(), 10);
    for (case_index, case) in fixture.cases.into_iter().enumerate() {
        let original = case.original.map(ClrString::from_utf16);
        let mut builder = ResourceBuilder::new(original.clone());
        let mut context = None;
        assert_eq!(case.steps.len(), 11);
        for (index, step) in case.steps.into_iter().enumerate() {
            let error = match step.kind.as_str() {
                "context" => {
                    context = step.context.map(|id| Arc::new(Context(id)));
                    builder.with_context(context.clone());
                    None
                }
                "modifiers" => {
                    let called = Cell::new(0);
                    let modifiers = (0..step.count).map(|index| {
                        let call = step.calls.get(index);
                        let original = original.as_ref();
                        let called = &called;
                        move |input: Option<ClrString>| {
                            called.set(called.get() + 1);
                            let call = call.ok_or("unexpected modifier invocation")?;
                            assert_eq!(units(input.as_ref()), call.input);
                            if call.throws {
                                return Err("InvalidOperationException");
                            }
                            Ok(if call.output.is_none() {
                                None
                            } else if call.same_input {
                                input
                            } else if call.same_original {
                                original.cloned()
                            } else {
                                call.output.clone().map(ClrString::from_utf16)
                            })
                        }
                    });
                    let error = builder.with_modifiers(modifiers).err();
                    assert_eq!(called.get(), step.calls.len());
                    error
                }
                other => return Err(format!("unknown builder step {other}").into()),
            };
            assert_eq!(error, step.error.as_deref());
            let uri_calls = Cell::new(0);
            let info = builder.build_with_uri_resolver(
                PathFlavor::Unix,
                &"/fixture".into(),
                &"-".into(),
                |effective| {
                    uri_calls.set(uri_calls.get() + 1);
                    assert_eq!(units(Some(effective)), step.effective);
                    step.uri.as_ref().map(|parts| {
                        let local = ClrString::from_utf16(parts.local_path.clone());
                        if parts.is_file {
                            UriLocation::File(local)
                        } else {
                            UriLocation::Url {
                                scheme: ClrString::from_utf16(parts.scheme.clone()),
                                host: ClrString::from_utf16(parts.host.clone()),
                                port: parts.port,
                                local_path: local,
                            }
                        }
                    })
                },
                |_| false,
            );
            assert_eq!(uri_calls.get(), usize::from(step.effective.is_some()));
            assert_eq!(
                info.as_ref().map(snapshot).unwrap_or(Value::Null),
                step.result,
                "case {case_index}, step {index}"
            );
            let resolved =
                builder.build(PathFlavor::Unix, &"/fixture".into(), &"-".into(), |_| false);
            assert_eq!(
                resolved.as_ref().map(snapshot).unwrap_or(Value::Null),
                step.result,
                "built-in resolver: case {case_index}, step {index}"
            );
            if let Some(info) = info {
                if let (Some(expected), Some(actual)) = (&context, &info.context) {
                    assert!(Arc::ptr_eq(expected, actual));
                }
                if let (Some(expected), Some(actual)) = (&original, &info.original_path) {
                    assert!(expected.ptr_eq(actual));
                }
            }
        }
    }
    Ok(())
}
