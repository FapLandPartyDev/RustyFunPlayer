//! Permanent default-policy witnesses from native.NET9/Newtonsoft13.0.3.
//! UTC is supplied explicitly; these do not select or certify a host timezone.

use rfp_core::{
    script::json_reader::{
        DateParser,
        dates::{DateError, Kind, RoundtripDates, Utc},
    },
    text::ClrString,
};
use std::error::Error;

#[test]
fn microsoft_milliseconds_wrap_before_datetime_range_validation() -> Result<(), Box<dyn Error>> {
    let mut parser = RoundtripDates { timezone: Utc };
    for (input, ticks) in [
        ("/Date(9223372036854775807)/", 621_355_967_999_990_000),
        ("/Date(-9223372036854775808)/", 621_355_968_000_000_000),
    ] {
        let date = parser
            .parse(&ClrString::from(input), 1)?
            .ok_or("missing date")?;
        assert_eq!(date.ticks, ticks);
        assert_eq!(date.kind, Kind::Utc);
    }
    assert!(matches!(
        parser.parse(&ClrString::from("/Date(-62135596800001)/"), 1),
        Err(DateError::TicksRange)
    ));
    assert!(matches!(
        parser.parse(&ClrString::from("/Date(253402300800000)/"), 1),
        Err(DateError::TicksRange)
    ));
    Ok(())
}

#[test]
fn reference_position_changes_microsoft_offset_minute_validation() -> Result<(), Box<dyn Error>> {
    let mut parser = RoundtripDates { timezone: Utc };
    let text = ClrString::from("/Date(0+00xx)/");
    assert!(parser.parse(&text, 1)?.is_none());
    let date = parser
        .parse(&text, 2)?
        .ok_or("missing date after offset-minute suppression")?;
    assert_eq!(date.ticks, 621_355_968_000_000_000);
    assert_eq!(date.kind, Kind::Local);
    Ok(())
}

#[test]
fn iso_zone_parser_retains_original_suffix_quirks_and_day_rollover_failure()
-> Result<(), Box<dyn Error>> {
    let mut parser = RoundtripDates { timezone: Utc };
    for input in ["1970-01-01T00:00:00:", "1970-01-01T00:00:0012"] {
        let date = parser
            .parse(&ClrString::from(input), 1)?
            .ok_or("missing original suffix variant")?;
        assert_eq!(date.ticks, 621_355_968_000_000_000);
        assert_eq!(date.kind, Kind::Unspecified);
    }
    assert!(matches!(
        parser.parse(&ClrString::from("9999-12-31T24:00:00"), 1),
        Err(DateError::AddDaysRange)
    ));
    Ok(())
}
