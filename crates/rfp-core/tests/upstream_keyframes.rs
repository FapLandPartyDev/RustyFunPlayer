mod common;

use std::error::Error;

use common::{assert_float, decode};
use rfp_core::{
    keyframes::{Keyframe, Keyframes},
    math::Interpolation,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    collections: Vec<Collection>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Collection {
    input: Vec<Frame>,
    frames: Vec<Frame>,
    probes: Vec<Probe>,
    segments: Vec<Segment>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Frame {
    position: String,
    value: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Probe {
    position: String,
    before: isize,
    after: usize,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Segment {
    index: usize,
    is_gap: bool,
    skip_gap: usize,
    gap_duration: String,
    duration: String,
    samples: Vec<Sample>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Sample {
    mode: String,
    position: String,
    value: String,
}

#[test]
fn keyframes_match_untouched_upstream_vectors() -> Result<(), Box<dyn Error>> {
    let fixture: Fixture =
        serde_json::from_str(include_str!("../../../parity/fixtures/upstream-core.json"))?;
    for (case, collection) in fixture.collections.into_iter().enumerate() {
        let mut frames = Keyframes::default();
        for frame in collection.input {
            frames.insert(Keyframe::new(
                decode(&frame.position)?,
                decode(&frame.value)?,
            ));
        }
        assert_eq!(
            frames.len(),
            collection.frames.len(),
            "collection {case}: frame count"
        );
        for (actual, expected) in frames.iter().zip(&collection.frames) {
            assert_float(
                actual.position,
                decode(&expected.position)?,
                format_args!("collection {case}: position"),
            );
            assert_float(
                actual.value,
                decode(&expected.value)?,
                format_args!("collection {case}: value"),
            );
        }
        for probe in collection.probes {
            let position = decode(&probe.position)?;
            assert_eq!(
                frames.index_before(position),
                probe.before,
                "collection {case}: before {position}"
            );
            assert_eq!(
                frames.index_after(position),
                probe.after,
                "collection {case}: after {position}"
            );
        }
        for segment in collection.segments {
            assert_eq!(
                frames.is_gap(segment.index),
                segment.is_gap,
                "collection {case}: gap"
            );
            assert_eq!(
                frames.skip_gap(segment.index),
                Some(segment.skip_gap),
                "collection {case}: skip gap"
            );
            assert_float(
                frames.gap_duration(segment.index).unwrap_or(-1.0),
                decode(&segment.gap_duration)?,
                "gap duration",
            );
            assert_float(
                frames.segment_duration(segment.index).unwrap_or(-1.0),
                decode(&segment.duration)?,
                "segment duration",
            );
            for sample in segment.samples {
                let mode = match sample.mode.as_str() {
                    "linear" => Interpolation::Linear,
                    "pchip" => Interpolation::Pchip,
                    "makima" => Interpolation::Makima,
                    "step" => Interpolation::Step,
                    other => return Err(format!("Unknown oracle interpolation: {other}").into()),
                };
                let value = frames
                    .interpolate(segment.index, decode(&sample.position)?, mode)
                    .ok_or("Oracle provided an invalid segment")?;
                assert_float(
                    value,
                    decode(&sample.value)?,
                    format_args!(
                        "collection {case}, segment {}, mode {mode:?}",
                        segment.index
                    ),
                );
            }
        }
    }
    Ok(())
}

#[test]
fn construction_keeps_first_duplicate_and_exact_search_excludes_current_frame() {
    let frames = Keyframes::from_frames([
        Keyframe::new(1.0, 0.2),
        Keyframe::new(0.0, 0.1),
        Keyframe::new(1.0, 0.9),
    ]);
    assert_eq!(
        &*frames,
        &[Keyframe::new(0.0, 0.1), Keyframe::new(1.0, 0.2)]
    );
    assert_eq!(frames.index_before(1.0), 0);
    assert_eq!(frames.advance_index(-1, 1.0), 1);
    assert_eq!(frames.advance_index(isize::MAX, 1.0), isize::MAX);
    assert_eq!(frames.interpolate(1, 1.0, Interpolation::Linear), None);
}
