//! Default JSON.NET DateTime/RoundtripKind acquisition, with no custom date
//! format. Local timezone conversion belongs to the supplied runtime boundary.
//! Source: Newtonsoft.Json13.0.3 DateTimeParser/DateTimeUtils (MIT).

use super::{DateParser, values::small_integer};
use crate::text::ClrString;

pub const MAX_TICKS: i64 = 3_155_378_975_999_999_999;
const EPOCH: i64 = 621_355_968_000_000_000;
const SECOND: i64 = 10_000_000;
const DAY: i64 = 86400 * SECOND;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Unspecified,
    Utc,
    Local,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DateTime {
    pub ticks: i64,
    pub kind: Kind,
    pub ambiguous_dst: bool,
}

impl DateTime {
    fn new(ticks: i64, kind: Kind) -> Self {
        Self {
            ticks,
            kind,
            ambiguous_dst: false,
        }
    }
}

pub trait LocalTimeZone {
    type Error: std::error::Error + Send + Sync + 'static;
    fn to_local(&mut self, utc_ticks: i64) -> Result<DateTime, Self::Error>;
    fn offset(&mut self, local_ticks: i64) -> Result<i64, Self::Error>;
}

/// An explicitly selected UTC local timezone, not a fallback for an unresolved
/// host timezone. Native callers must supply the actual runtime zone.
#[derive(Debug)]
pub struct Utc;
impl LocalTimeZone for Utc {
    type Error = std::convert::Infallible;
    fn to_local(&mut self, ticks: i64) -> Result<DateTime, Self::Error> {
        Ok(DateTime::new(ticks, Kind::Local))
    }
    fn offset(&mut self, _: i64) -> Result<i64, Self::Error> {
        Ok(0)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DateError<E: std::error::Error> {
    #[error("DateTime constructor ticks are out of range")]
    TicksRange,
    #[error("DateTime.AddDays result is out of range")]
    AddDaysRange,
    #[error(transparent)]
    TimeZone(E),
}

#[derive(Debug)]
pub struct RoundtripDates<T> {
    pub timezone: T,
}

impl<T: LocalTimeZone> DateParser for RoundtripDates<T> {
    type Date = DateTime;
    type Error = DateError<T::Error>;

    fn parse(&mut self, text: &ClrString, start: usize) -> Result<Option<DateTime>, Self::Error> {
        let text: Vec<_> = text.utf16_units().collect();
        if text.len() >= 9
            && text.starts_with(&[47, 68, 97, 116, 101, 40])
            && text.ends_with(&[41, 47])
        {
            return self.microsoft(&text, start);
        }
        if !(19..=40).contains(&text.len()) || text[10] != 84 {
            return Ok(None);
        }
        let Some(parsed) = Iso::parse(&text) else {
            return Ok(None);
        };
        if parsed.ticks > MAX_TICKS {
            return Err(DateError::AddDaysRange);
        }
        let mut ticks = parsed.ticks;
        match parsed.zone {
            Zone::Unspecified => Ok(Some(DateTime::new(ticks, Kind::Unspecified))),
            Zone::Utc => Ok(Some(DateTime::new(ticks, Kind::Utc))),
            Zone::West | Zone::East => {
                let offset = (i64::from(parsed.zone_hour) * 60 + i64::from(parsed.zone_minute))
                    * 60
                    * SECOND;
                ticks += if parsed.zone == Zone::West {
                    offset
                } else {
                    -offset
                };
                if (0..=MAX_TICKS).contains(&ticks) {
                    return self
                        .timezone
                        .to_local(ticks)
                        .map(Some)
                        .map_err(DateError::TimeZone);
                }
                ticks += self
                    .timezone
                    .offset(parsed.ticks)
                    .map_err(DateError::TimeZone)?;
                Ok(Some(DateTime::new(ticks.clamp(0, MAX_TICKS), Kind::Local)))
            }
        }
    }
}

impl<T: LocalTimeZone> RoundtripDates<T> {
    fn microsoft(
        &mut self,
        text: &[u16],
        start: usize,
    ) -> Result<Option<DateTime>, DateError<T::Error>> {
        // The first minus may be the timestamp's sign. Offset discovery starts
        // at relative index7 and searches plus before minus, as in the source.
        let suffix = &text[7..text.len() - 1];
        let offset = suffix
            .iter()
            .position(|unit| *unit == 43)
            .or_else(|| suffix.iter().position(|unit| *unit == 45))
            .map(|index| index + 7);
        if let Some(index) = offset {
            if signed_pair(text, index + 1).is_none() {
                return Ok(None);
            }
            // This is intentionally the original absolute-index subtraction.
            // Prefix position can suppress offset-minute validation.
            if text.len().saturating_sub(index + start) > 5
                && signed_pair(text, index + 3).is_none()
            {
                return Ok(None);
            }
        }
        let end = offset.unwrap_or(text.len() - 2);
        let Some(millis) = small_integer(&text[6..end]) else {
            return Ok(None);
        };
        let ticks = millis.wrapping_mul(10_000).wrapping_add(EPOCH);
        if !(0..=MAX_TICKS).contains(&ticks) {
            return Err(DateError::TicksRange);
        }
        match offset {
            Some(_) => self
                .timezone
                .to_local(ticks)
                .map(Some)
                .map_err(DateError::TimeZone),
            None => Ok(Some(DateTime::new(ticks, Kind::Utc))),
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Zone {
    Unspecified,
    Utc,
    West,
    East,
}

struct Iso {
    ticks: i64,
    zone: Zone,
    zone_hour: u16,
    zone_minute: u16,
}

impl Iso {
    fn parse(text: &[u16]) -> Option<Self> {
        let year = digits(text, 0, 4)?;
        let month = digits(text, 5, 2)?;
        let day = digits(text, 8, 2)?;
        if year == 0
            || text.get(4) != Some(&45)
            || text.get(7) != Some(&45)
            || !(1..=12).contains(&month)
        {
            return None;
        }
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let months = if leap {
            [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335, 366]
        } else {
            [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334, 365]
        };
        let month = usize::from(month);
        if day == 0 || i64::from(day) > months[month] - months[month - 1] {
            return None;
        }
        let hour = digits(text, 11, 2)?;
        let minute = digits(text, 14, 2)?;
        let second = digits(text, 17, 2)?;
        if hour > 24
            || minute >= 60
            || second >= 60
            || text.get(13) != Some(&58)
            || text.get(16) != Some(&58)
            || (hour == 24 && (minute != 0 || second != 0))
        {
            return None;
        }
        let mut position = 19;
        let mut fraction = 0_i64;
        if text.get(position) == Some(&46) {
            position += 1;
            let initial = position;
            while position < text.len() && position - initial < 7 {
                let Some(digit) = text[position].checked_sub(48).filter(|digit| *digit <= 9) else {
                    break;
                };
                fraction = fraction * 10 + i64::from(digit);
                position += 1;
            }
            let count = position - initial;
            if count == 0 || (hour == 24 && fraction != 0) {
                return None;
            }
            fraction *= 10_i64.pow((7 - count) as u32);
        }
        let prior = i64::from(year) - 1;
        let days = prior * 365 + prior / 4 - prior / 100
            + prior / 400
            + months[month - 1]
            + i64::from(day)
            - 1;
        let ticks = days * DAY
            + (i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second)) * SECOND
            + fraction;
        let (zone, zone_hour, zone_minute) = zone(text, position)?;
        Some(Self {
            ticks,
            zone,
            zone_hour,
            zone_minute,
        })
    }
}

fn zone(text: &[u16], mut position: usize) -> Option<(Zone, u16, u16)> {
    let mut zone = Zone::Unspecified;
    let mut hour = 0;
    let mut minute = 0;
    if let Some(&first) = text.get(position) {
        if matches!(first, 90 | 122) {
            zone = Zone::Utc;
            position += 1;
        } else {
            if let Some(value) = digits(text, position + 1, 2) {
                hour = value;
                match first {
                    45 => {
                        zone = Zone::West;
                        position += 3;
                    }
                    43 => {
                        zone = Zone::East;
                        position += 3;
                    }
                    _ => {}
                }
            }
            if position < text.len() {
                if text[position] == 58 {
                    position += 1;
                }
                if let Some(value) = digits(text, position, 2) {
                    minute = value;
                    position += 2;
                }
            }
        }
    }
    (position == text.len()).then_some((zone, hour, minute))
}

fn digits(text: &[u16], start: usize, count: usize) -> Option<u16> {
    let mut value = 0;
    for unit in text.get(start..start + count)? {
        value = value * 10 + unit.checked_sub(48).filter(|digit| *digit <= 9)?;
    }
    Some(value)
}

fn signed_pair(text: &[u16], start: usize) -> Option<i64> {
    small_integer(text.get(start..start + 2)?)
}
