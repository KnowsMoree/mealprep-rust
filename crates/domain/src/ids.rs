//! Indonesian rupiah as an integer newtype: money is never a float.

use std::fmt;
use std::ops::{Add, Mul};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A non-negative rupiah amount.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Idr(i64);

/// A negative amount was used where an [`Idr`] is required.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("IDR amount must be non-negative, got {0}")]
pub struct InvalidIdr(pub i64);

impl Idr {
    pub const ZERO: Idr = Idr(0);

    pub fn as_i64(self) -> i64 {
        self.0
    }

    /// Round to the nearest 1,000 IDR (half rounds up), the spec's estimate precision.
    pub fn round_to_thousand(self) -> Idr {
        Idr((self.0 + 500) / 1_000 * 1_000)
    }
}

impl TryFrom<i64> for Idr {
    type Error = InvalidIdr;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        if value < 0 {
            Err(InvalidIdr(value))
        } else {
            Ok(Idr(value))
        }
    }
}

impl From<Idr> for i64 {
    fn from(value: Idr) -> Self {
        value.0
    }
}

impl Add for Idr {
    type Output = Idr;

    fn add(self, rhs: Idr) -> Idr {
        Idr(self.0 + rhs.0)
    }
}

impl Mul<i32> for Idr {
    type Output = Idr;

    fn mul(self, rhs: i32) -> Idr {
        Idr(self.0 * i64::from(rhs))
    }
}

impl fmt::Display for Idr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Serialize for Idr {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i64(self.0)
    }
}

impl<'de> Deserialize<'de> for Idr {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = i64::deserialize(deserializer)?;
        Idr::try_from(value).map_err(serde::de::Error::custom)
    }
}
