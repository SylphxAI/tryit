//! Verified store facts project into the same access check as Money.

mod store;
pub use store::{active, record, void};

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

pub const APP_ID: &str = "fun.tryit.app";
pub const PASS_MS: i64 = 72 * 3_600_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sku {
    PlusMonthly,
    PlusAnnual,
    FamilyMonthly,
    FamilyAnnual,
    Pass,
}

impl Sku {
    pub fn parse(sku: &str) -> Option<Self> {
        match sku {
            "tryit_plus_monthly" => Some(Self::PlusMonthly),
            "tryit_plus_annual" => Some(Self::PlusAnnual),
            "tryit_family_monthly" => Some(Self::FamilyMonthly),
            "tryit_family_annual" => Some(Self::FamilyAnnual),
            "tryit_3day_pass" => Some(Self::Pass),
            _ => None,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::PlusMonthly => "tryit_plus_monthly",
            Self::PlusAnnual => "tryit_plus_annual",
            Self::FamilyMonthly => "tryit_family_monthly",
            Self::FamilyAnnual => "tryit_family_annual",
            Self::Pass => "tryit_3day_pass",
        }
    }

    pub fn family(self) -> bool {
        matches!(self, Self::FamilyMonthly | Self::FamilyAnnual)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Ownership {
    Purchased,
    FamilyShared,
}

impl Ownership {
    pub fn code(self) -> &'static str {
        match self {
            Self::Purchased => "PURCHASED",
            Self::FamilyShared => "FAMILY_SHARED",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError {
    Invalid,
    Unavailable,
    Conflict,
}

pub type Result<T> = std::result::Result<T, StoreError>;

pub struct Purchase {
    pub provider: &'static str,
    pub receipt_key: String,
    pub account: Option<Uuid>,
    pub family_app_transaction: Option<String>,
    pub sku: Sku,
    pub ownership: Ownership,
    pub starts: DateTime<Utc>,
    pub expires: DateTime<Utc>,
    pub observed: DateTime<Utc>,
    pub revoked: bool,
}

pub fn from_ms(ms: i64) -> Result<DateTime<Utc>> {
    DateTime::from_timestamp_millis(ms).ok_or(StoreError::Invalid)
}

pub fn pass_end(start_ms: i64) -> Result<DateTime<Utc>> {
    from_ms(start_ms.checked_add(PASS_MS).ok_or(StoreError::Invalid)?)
}
