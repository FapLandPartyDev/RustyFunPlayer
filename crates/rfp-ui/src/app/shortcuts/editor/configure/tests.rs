use super::*;

#[test]
fn formatted_shortcut_values_accept_the_displayed_units() {
    assert_eq!(parse_numeric_value("75", Some("{0:P0}")), Some(0.75));
    assert_eq!(parse_numeric_value("75%", Some("{0:P0}")), Some(0.75));
    assert_eq!(
        parse_numeric_value("1.23%", Some("{0:P2}")),
        Some(1.23 / 100.0)
    );
    assert_eq!(parse_numeric_value("6.25s", Some("{0:F2}s")), Some(6.25));
    assert_eq!(parse_numeric_value("6.25", Some("{0:F2}s")), Some(6.25));
    assert_eq!(
        parse_numeric_value("-0%", Some("{0:P0}")).map(f64::to_bits),
        Some((-0.0_f64).to_bits())
    );
    assert!(parse_numeric_value("NaN%", Some("{0:P0}")).is_none());
}
