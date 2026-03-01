//! Hot paths measured against MultiFunPlayer 1.32.1.
//!
//! Every workload here has a twin in `tools/bench/upstream/Program.cs` that
//! runs the unchanged upstream source on the same input. Keep the generators,
//! sizes and benchmark names identical in both files; `tools/bench/compare.py`
//! matches results by name and fails when the port is not faster.

use std::{fmt::Write, hint::black_box};

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use rfp_core::{
    axis::AxisId,
    keyframes::Keyframes,
    math::Interpolation,
    script::{Script, read_funscript},
    tcode::TCode,
};

const ACTIONS: usize = 20_000;
const TICKS: usize = 10_000;
const TICK_SECONDS: f64 = 0.005;
const SEEKS: usize = 10_000;
const FRAMES: usize = 1_000;
const PRECISION: u8 = 4;
const INTERVAL_MS: f64 = 20.0;

/// About 1000 seconds of motion with jittered 50 ms spacing.
fn funscript() -> String {
    let mut text = String::from(r#"{"version":"1.0","inverted":false,"range":100,"actions":["#);
    for index in 0..ACTIONS {
        if index > 0 {
            text.push(',');
        }
        let at = index * 50 + index * 37 % 23;
        let pos = index * 61 % 101;
        let _ = write!(text, r#"{{"at":{at},"pos":{pos}}}"#);
    }
    text.push_str("]}");
    text
}

fn keyframes(text: &str) -> Keyframes {
    match read_funscript(text, &AxisId::SR6) {
        Ok(Script::Single(resource)) => resource
            .keyframes
            .map(|keyframes| (*keyframes).clone())
            .unwrap_or_default(),
        _ => Keyframes::default(),
    }
}

/// Deterministic seek targets from a 64-bit LCG, uniform over the script.
fn seek_positions(duration: f64) -> Vec<f64> {
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    (0..SEEKS)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 11) as f64 / (1_u64 << 53) as f64 * duration
        })
        .collect()
}

fn frame_value(frame: usize, axis: usize) -> f64 {
    ((frame * 7_919 + axis * 104_729) % 10_000) as f64 / 9_999.0
}

/// One playback pass: advance the cursor each tick and interpolate, as the
/// script value provider does at 200 Hz.
fn playback(keyframes: &Keyframes, mode: Interpolation) -> f64 {
    let mut index = keyframes.index_before(0.0);
    let mut sum = 0.0;
    for tick in 0..TICKS {
        let position = tick as f64 * TICK_SECONDS;
        index = keyframes.advance_index(index, position);
        if let Ok(current) = usize::try_from(index)
            && let Some(value) = keyframes.interpolate(current, position, mode)
        {
            sum += value;
        }
    }
    sum
}

fn bench(criterion: &mut Criterion) {
    let text = funscript();
    let keyframes = keyframes(&text);
    assert_eq!(keyframes.len(), ACTIONS);

    let mut group = criterion.benchmark_group("funscript");
    group.throughput(Throughput::Elements(ACTIONS as u64));
    group.bench_function("parse", |bencher| {
        bencher.iter(|| read_funscript(black_box(&text), &AxisId::SR6));
    });
    group.finish();

    let mut group = criterion.benchmark_group("keyframes");
    group.throughput(Throughput::Elements(TICKS as u64));
    for (name, mode) in [
        ("playback_linear", Interpolation::Linear),
        ("playback_pchip", Interpolation::Pchip),
        ("playback_makima", Interpolation::Makima),
    ] {
        group.bench_function(name, |bencher| {
            bencher.iter(|| playback(black_box(&keyframes), mode));
        });
    }
    let duration = keyframes.last().map_or(0.0, |frame| frame.position);
    let seeks = seek_positions(duration);
    group.throughput(Throughput::Elements(SEEKS as u64));
    group.bench_function("seek", |bencher| {
        bencher.iter(|| {
            let keyframes = black_box(&keyframes);
            seeks
                .iter()
                .map(|&position| keyframes.index_before(position))
                .sum::<isize>()
        });
    });
    group.finish();

    let tcode = match TCode::new(PRECISION) {
        Ok(tcode) => tcode,
        Err(error) => panic!("{error}"),
    };
    let mut group = criterion.benchmark_group("tcode");
    group.throughput(Throughput::Elements(FRAMES as u64));
    group.bench_function("frame_sr6", |bencher| {
        let mut buffer = String::with_capacity(64);
        bencher.iter(|| {
            let mut bytes = 0;
            for frame in 0..FRAMES {
                buffer.clear();
                let values = AxisId::SR6
                    .into_iter()
                    .enumerate()
                    .map(|(axis, id)| (id, frame_value(frame, axis)));
                let _ = tcode.write_frame(&mut buffer, values, Some(black_box(INTERVAL_MS)));
                bytes += black_box(&buffer).len();
            }
            bytes
        });
    });
    group.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
