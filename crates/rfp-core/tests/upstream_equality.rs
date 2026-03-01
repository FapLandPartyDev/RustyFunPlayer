use std::{error::Error, sync::Arc};

use rfp_core::{
    keyframes::{Keyframe, Keyframes},
    script::{Bookmark, Chapter, Origin, Resource},
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    engine: Engine,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Engine {
    equality: Equality,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Equality {
    numbers: Vec<Numbers>,
    resources: Vec<Origins>,
    linked_resources: Vec<LinkedOrigins>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Numbers {
    left: String,
    right: String,
    position: bool,
    value: bool,
    chapter_start: bool,
    chapter_end: bool,
    bookmark: bool,
    collection: bool,
    resource: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Origins {
    left_name: Option<String>,
    left_source: Option<String>,
    right_name: Option<String>,
    right_source: Option<String>,
    equal: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LinkedOrigins {
    #[serde(flatten)]
    origin: Origins,
    left_linked: bool,
    right_linked: bool,
    object_equal: bool,
    base_operator: bool,
    interface_operator: bool,
    equal_hash: bool,
}

#[test]
fn record_and_resource_equality_match_dotnet() -> Result<(), Box<dyn Error>> {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../parity/fixtures/upstream-engine.json"
    ))?;
    for case in fixture.engine.equality.numbers {
        let left = f64::from_bits(u64::from_str_radix(&case.left, 16)?);
        let right = f64::from_bits(u64::from_str_radix(&case.right, 16)?);
        assert_eq!(
            Keyframe::new(left, 0.5) == Keyframe::new(right, 0.5),
            case.position
        );
        assert_eq!(
            Keyframe::new(0.0, left) == Keyframe::new(0.0, right),
            case.value
        );
        let chapter = |start, end| Chapter {
            name: Some("x".into()),
            start,
            end,
        };
        assert_eq!(
            chapter(left, 1.0) == chapter(right, 1.0),
            case.chapter_start
        );
        assert_eq!(chapter(0.0, left) == chapter(0.0, right), case.chapter_end);
        let bookmark = |position| Bookmark {
            name: Some("x".into()),
            position,
        };
        assert_eq!(bookmark(left) == bookmark(right), case.bookmark);
        let left = Keyframes::from_frames([Keyframe::new(0.0, left)]);
        let right = Keyframes::from_frames([Keyframe::new(0.0, right)]);
        assert_eq!(left == right, case.collection);
        let origin = Origin::new(Some("x"), Some("source"));
        assert_eq!(
            Resource {
                origin: origin.clone(),
                keyframes: Some(left.into()),
                ..Resource::default()
            } == Resource {
                origin,
                keyframes: Some(right.into()),
                ..Resource::default()
            },
            case.resource
        );
    }
    for case in fixture.engine.equality.resources {
        let left = Resource {
            origin: Origin::new(case.left_name.as_deref(), case.left_source.as_deref()),
            ..Resource::default()
        };
        let right = Resource {
            origin: Origin::new(case.right_name.as_deref(), case.right_source.as_deref()),
            ..Resource::default()
        };
        assert_eq!(left == right, case.equal);
    }
    assert_eq!(fixture.engine.equality.linked_resources.len(), 144);
    for case in fixture.engine.equality.linked_resources {
        let resource = |name: Option<&str>, source: Option<&str>, linked| {
            let resource = Resource {
                origin: Origin::new(name, source),
                ..Resource::default()
            };
            Arc::new(if linked {
                Resource::link_to(&resource)
            } else {
                resource
            })
        };
        let left = resource(
            case.origin.left_name.as_deref(),
            case.origin.left_source.as_deref(),
            case.left_linked,
        );
        let right = resource(
            case.origin.right_name.as_deref(),
            case.origin.right_source.as_deref(),
            case.right_linked,
        );
        assert_eq!(left.clr_equals(&right), case.origin.equal);
        assert_eq!(left.clr_equals(&right), case.object_equal);
        assert_eq!(left.clr_equals(&right), case.base_operator);
        assert_eq!(Arc::ptr_eq(&left, &right), case.interface_operator);
        assert!(case.equal_hash);
        assert_eq!(
            left == right,
            right == left,
            "Rust structural equality stays symmetric"
        );
    }
    Ok(())
}
