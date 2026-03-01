//! .NET 9 TimeSpan conversion used at original media-message boundaries.
//!
//! Conversion order follows dotnet/runtime v9.0.0 TimeSpan.cs (MIT).

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct TimeSpan(pub(crate) i64);

impl TimeSpan {
    pub const fn from_ticks(ticks: i64) -> Self {
        Self(ticks)
    }

    pub const fn ticks(self) -> i64 {
        self.0
    }

    pub fn seconds(self) -> f64 {
        self.0 as f64 / 10_000_000.0
    }

    /// Truncate after scaling, including the original rounded i64::MAX boundary.
    /// Signed zero becomes zero ticks; invalid and overflowing inputs remain errors.
    pub fn from_seconds(seconds: f64) -> Result<Self, TimeSpanError> {
        if seconds.is_nan() {
            return Err(TimeSpanError::NotANumber);
        }
        let ticks = seconds * 10_000_000.0;
        if ticks > i64::MAX as f64 || ticks < i64::MIN as f64 {
            return Err(TimeSpanError::Overflow);
        }
        Ok(Self(ticks as i64))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum TimeSpanError {
    #[error("media time cannot be NaN")]
    NotANumber,
    #[error("media time exceeds the TimeSpan range")]
    Overflow,
}
