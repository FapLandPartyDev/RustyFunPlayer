mod common;

use std::{error::Error, fmt};

use rfp_core::{
    axis::AxisId,
    script::{self, Resource, Script},
    text::ClrString,
};
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};

use common::{assert_float, decode};

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    scripts: Vec<Case>,
    csv: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Case {
    text: String,
    result: ExpectedResult,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ExpectedResult {
    success: bool,
    multi_axis: bool,
    resource: Option<ExpectedResource>,
    name: Option<String>,
    source: Option<String>,
    resources: Option<OrderedResources>,
}

struct OrderedResources(Vec<(AxisId, ExpectedResource)>);

impl<'de> Deserialize<'de> for OrderedResources {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct OrderedVisitor;
        impl<'de> Visitor<'de> for OrderedVisitor {
            type Value = OrderedResources;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an ordered axis resource map")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(OrderedResources(entries))
            }
        }
        deserializer.deserialize_map(OrderedVisitor)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ExpectedResource {
    name: Option<String>,
    source: Option<String>,
    frames: Option<Vec<Frame>>,
    chapters: Option<Vec<Chapter>>,
    bookmarks: Option<Vec<Bookmark>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Frame {
    position: String,
    value: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Chapter {
    name: Option<String>,
    start: String,
    end: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Bookmark {
    name: Option<String>,
    position: String,
}

fn compare_resource(actual: &Resource, expected: &ExpectedResource) -> Result<(), Box<dyn Error>> {
    assert_eq!(
        actual.origin.name,
        expected.name.as_deref().map(ClrString::from)
    );
    assert_eq!(
        actual.origin.source,
        expected.source.as_deref().map(ClrString::from)
    );
    assert_eq!(
        actual.keyframes.is_some(),
        expected.frames.is_some(),
        "keyframe presence"
    );
    if let (Some(actual), Some(expected)) = (&actual.keyframes, &expected.frames) {
        // Unlike upstream, readers drop frames with a NaN timestamp.
        let expected: Vec<_> = expected
            .iter()
            .filter(|frame| decode(&frame.position).map_or(true, |position| !position.is_nan()))
            .collect();
        assert_eq!(actual.len(), expected.len(), "keyframe count");
        for (actual, expected) in actual.iter().zip(expected) {
            assert_float(
                actual.position,
                decode(&expected.position)?,
                "keyframe position",
            );
            assert_float(actual.value, decode(&expected.value)?, "keyframe value");
        }
    }
    assert_eq!(
        actual.chapters.is_some(),
        expected.chapters.is_some(),
        "chapter presence"
    );
    if let (Some(actual), Some(expected)) = (&actual.chapters, &expected.chapters) {
        assert_eq!(actual.len(), expected.len(), "chapter count");
        for (actual, expected) in actual.iter().zip(expected) {
            assert_eq!(
                actual.name,
                expected.name.as_deref().map(ClrString::from),
                "chapter name"
            );
            assert_float(actual.start, decode(&expected.start)?, "chapter start");
            assert_float(actual.end, decode(&expected.end)?, "chapter end");
        }
    }
    assert_eq!(
        actual.bookmarks.is_some(),
        expected.bookmarks.is_some(),
        "bookmark presence"
    );
    if let (Some(actual), Some(expected)) = (&actual.bookmarks, &expected.bookmarks) {
        assert_eq!(actual.len(), expected.len(), "bookmark count");
        for (actual, expected) in actual.iter().zip(expected) {
            assert_eq!(
                actual.name,
                expected.name.as_deref().map(ClrString::from),
                "bookmark name"
            );
            assert_float(
                actual.position,
                decode(&expected.position)?,
                "bookmark position",
            );
        }
    }
    Ok(())
}

#[test]
fn readers_match_untouched_upstream() -> Result<(), Box<dyn Error>> {
    let fixture: Fixture =
        serde_json::from_str(include_str!("../../../parity/fixtures/upstream-core.json"))?;
    let axes = ["L0", "L1", "L2", "R0", "R1", "R2", "V0", "A0", "A1", "A2"]
        .into_iter()
        .map(str::parse)
        .collect::<Result<Vec<AxisId>, _>>()?;
    let cases = fixture
        .scripts
        .into_iter()
        .map(|case| {
            let result = script::read_funscript(&case.text, &axes).map(|script| {
                script.with_origin(script::Origin::new(
                    Some("fixture.funscript"),
                    Some("oracle"),
                ))
            });
            (case, result)
        })
        .chain(fixture.csv.into_iter().map(|case| {
            let result = script::read_csv(&case.text).map(|script| {
                script.with_origin(script::Origin::new(Some("fixture.csv"), Some("oracle")))
            });
            (case, result)
        }));
    for (case, actual) in cases {
        assert_eq!(
            actual.is_ok(),
            case.result.success,
            "{}: {actual:?}",
            case.text
        );
        let Ok(actual) = actual else { continue };
        assert_eq!(
            actual.is_multi_axis(),
            case.result.multi_axis,
            "{}",
            case.text
        );
        assert_eq!(
            actual.origin().name,
            case.result.name.as_deref().map(ClrString::from)
        );
        assert_eq!(
            actual.origin().source,
            case.result.source.as_deref().map(ClrString::from)
        );
        match (actual, case.result.resource, case.result.resources) {
            (Script::Single(actual), Some(expected), None) => compare_resource(&actual, &expected)?,
            (
                Script::Multi {
                    resources: actual, ..
                },
                None,
                Some(expected),
            ) => {
                assert_eq!(actual.len(), expected.0.len(), "{}", case.text);
                for ((actual_axis, actual), (expected_axis, expected)) in
                    actual.iter().zip(expected.0.iter())
                {
                    assert_eq!(actual_axis, expected_axis, "axis order: {}", case.text);
                    compare_resource(actual, expected)?;
                }
            }
            _ => panic!("resource variant differs: {}", case.text),
        }
    }
    Ok(())
}
