//! Device axis identifiers. Parsing never changes case or accepts unconfigured aliases.

use std::{
    fmt::{self, Write},
    str::FromStr,
};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct AxisId([u8; 3]);

impl AxisId {
    pub const STROKE: Self = Self(*b"L0\0");
    pub const SR6: [Self; 6] = [
        Self(*b"L0\0"),
        Self(*b"L1\0"),
        Self(*b"L2\0"),
        Self(*b"R0\0"),
        Self(*b"R1\0"),
        Self(*b"R2\0"),
    ];

    pub fn as_bytes(&self) -> &[u8] {
        &self.0[..if self.0[2] == 0 { 2 } else { 3 }]
    }
}

impl FromStr for AxisId {
    type Err = InvalidAxisId;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.as_bytes() {
            [letter, digit] if letter.is_ascii_uppercase() && digit.is_ascii_digit() => {
                Ok(Self([*letter, *digit, 0]))
            }
            // .NET's original ^[A-Z][0-9]$ regex also accepts one terminal LF.
            // Preserve it as a distinct identifier, including in protocol output.
            [letter, digit, b'\n'] if letter.is_ascii_uppercase() && digit.is_ascii_digit() => {
                Ok(Self([*letter, *digit, b'\n']))
            }
            _ => Err(InvalidAxisId),
        }
    }
}

impl fmt::Display for AxisId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.as_bytes() {
            f.write_char(char::from(*byte))?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error(
    "an axis must be an uppercase ASCII letter followed by a digit and an optional terminal LF"
)]
pub struct InvalidAxisId;

impl Serialize for AxisId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for AxisId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl serde::de::Visitor<'_> for Visitor {
            type Value = AxisId;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(
                    "an uppercase ASCII letter followed by a digit and an optional terminal LF",
                )
            }
            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<AxisId, E> {
                value.parse().map_err(E::custom)
            }
        }
        deserializer.deserialize_str(Visitor)
    }
}
