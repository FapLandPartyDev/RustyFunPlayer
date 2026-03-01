use std::fmt::Display;

pub fn decode(bits: &str) -> Result<f64, std::num::ParseIntError> {
    Ok(f64::from_bits(u64::from_str_radix(bits, 16)?))
}

pub fn assert_float(actual: f64, expected: f64, context: impl Display) {
    assert_eq!(
        actual.to_bits(),
        expected.to_bits(),
        "{context}: {actual} != {expected}"
    );
}
