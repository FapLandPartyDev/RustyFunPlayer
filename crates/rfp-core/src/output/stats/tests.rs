use std::error::Error;

use serde::Deserialize;

use super::*;

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Fixture {
    stats: Stats,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Stats {
    fixed: Vec<FixedCase>,
    polled: Vec<PolledCase>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FixedCase {
    steps: Vec<FixedStep>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct FixedStep {
    elapsed: String,
    interval: i32,
    rate: i32,
    jitter: i32,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PolledCase {
    steps: Vec<PolledStep>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PolledStep {
    axis: AxisId,
    duration: String,
    elapsed: String,
    average: String,
}

fn number(bits: &str) -> Result<f64, std::num::ParseIntError> {
    u64::from_str_radix(bits, 16).map(f64::from_bits)
}

#[test]
fn update_statistics_match_original_boundaries_queue_order_and_special_values()
-> Result<(), Box<dyn Error>> {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../../../parity/fixtures/upstream-output-4.json"
    ))?;
    for (case, fixture) in fixture.stats.fixed.into_iter().enumerate() {
        let mut actual = FixedUpdateStats::default();
        for (index, step) in fixture.steps.into_iter().enumerate() {
            actual.update(step.interval, number(&step.elapsed)?);
            assert_eq!(
                (actual.average_rate(), actual.jitter()),
                (step.rate, step.jitter),
                "fixed case {case}, step {index}"
            );
        }
    }
    for (case, fixture) in fixture.stats.polled.into_iter().enumerate() {
        let mut actual = PolledUpdateStats::new(AxisId::SR6);
        for (index, step) in fixture.steps.into_iter().enumerate() {
            actual.update(step.axis, number(&step.duration)?, number(&step.elapsed)?);
            assert_eq!(
                actual.average_error_milliseconds().to_bits(),
                u64::from_str_radix(&step.average, 16)?,
                "polled case {case}, step {index}"
            );
        }
    }
    Ok(())
}
