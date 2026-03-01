use std::{
    collections::hash_map::DefaultHasher,
    error::Error,
    hash::{Hash, Hasher},
    sync::Arc,
};

use rfp_core::media::{PathType, ResourceInfo};
use rfp_core::text::ClrString;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug)]
struct Context {
    id: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase", deny_unknown_fields)]
struct Snapshot {
    #[serde(rename = "Type")]
    path_type: i32,
    modified_path_units: Option<Vec<u16>>,
    original_path_units: Option<Vec<u16>>,
    source_units: Option<Vec<u16>>,
    name_units: Option<Vec<u16>>,
    modified_path: Option<String>,
    original_path: Option<String>,
    source: Option<String>,
    name: Option<String>,
    context: Option<i32>,
    is_file: bool,
    is_url: bool,
    is_modified: bool,
    path: Option<String>,
    path_units: Option<Vec<u16>>,
}

fn resource(value: &Value) -> Result<ResourceInfo<Context>, Box<dyn Error>> {
    let value: Snapshot = serde_json::from_value(value.clone())?;
    let resource = ResourceInfo {
        path_type: PathType::from_raw(value.path_type),
        modified_path: value.modified_path_units.map(ClrString::from_utf16),
        original_path: value.original_path_units.map(ClrString::from_utf16),
        source: value.source_units.map(ClrString::from_utf16),
        name: value.name_units.map(ClrString::from_utf16),
        context: value.context.map(|id| Arc::new(Context { id })),
    };
    assert_eq!(resource.is_file(), value.is_file);
    assert_eq!(resource.is_url(), value.is_url);
    assert_eq!(resource.is_modified(), value.is_modified);
    assert_eq!(units(resource.path()), value.path_units);
    assert_eq!(display(resource.path()), value.path);
    assert_eq!(
        display(resource.modified_path.as_ref()),
        value.modified_path
    );
    assert_eq!(
        display(resource.original_path.as_ref()),
        value.original_path
    );
    assert_eq!(display(resource.source.as_ref()), value.source);
    assert_eq!(display(resource.name.as_ref()), value.name);
    Ok(resource)
}

fn units(value: Option<&ClrString>) -> Option<Vec<u16>> {
    value.map(|value| value.utf16_units().collect())
}

fn display(value: Option<&ClrString>) -> Option<String> {
    value.map(ToString::to_string)
}

fn snapshot(value: &ResourceInfo<Context>) -> Value {
    json!({
        "Type":value.path_type.raw(), "ModifiedPath":display(value.modified_path.as_ref()),
        "OriginalPath":display(value.original_path.as_ref()), "Source":display(value.source.as_ref()),
        "Name":display(value.name.as_ref()), "Context":value.context.as_ref().map(|context|context.id),
        "IsFile":value.is_file(), "IsUrl":value.is_url(), "IsModified":value.is_modified(), "Path":display(value.path()),
        "ModifiedPathUnits":units(value.modified_path.as_ref()), "OriginalPathUnits":units(value.original_path.as_ref()),
        "SourceUnits":units(value.source.as_ref()), "NameUnits":units(value.name.as_ref()), "PathUnits":units(value.path()),
    })
}

fn checksum(value: &ResourceInfo<Context>) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn resource_identity_ignores_path_kind_modification_and_context() -> Result<(), Box<dyn Error>> {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-media-identity.json"
    ))?;
    assert_eq!(
        fixture["Upstream"],
        "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94"
    );
    assert_eq!(fixture["Runtime"], "9.0.0");
    let cases = fixture["Cases"]
        .as_array()
        .ok_or("missing identity cases")?;
    assert_eq!(cases.len(), 4096);
    for (index, case) in cases.iter().enumerate() {
        let left = resource(&case["Left"])?;
        let right = resource(&case["Right"])?;
        assert_eq!(json!(left == right), case["Equal"], "case {index}");
        assert_eq!(snapshot(&left.clone()), case["Clone"]);
        assert_eq!(snapshot(&left), case["Left"]);
        let clone = left.clone();
        for value in [
            &left.modified_path,
            &left.original_path,
            &left.source,
            &left.name,
        ]
        .into_iter()
        .flatten()
        {
            let round_trip = ClrString::from_utf16(value.utf16_units().collect::<Vec<_>>());
            assert_eq!(*value, round_trip);
            if let Some(text) = value.as_str() {
                assert_eq!(*value, ClrString::from(text));
            }
            assert!(value.ptr_eq(&value.clone()));
        }
        let shared = match (&left.context, &clone.context) {
            (Some(left), Some(right)) => Arc::ptr_eq(left, right),
            (None, None) => true,
            _ => false,
        };
        assert_eq!(json!(shared), case["SharedContext"]);
        assert_eq!(
            json!(left != right || checksum(&left) == checksum(&right)),
            case["EqualHash"]
        );
    }
    Ok(())
}
