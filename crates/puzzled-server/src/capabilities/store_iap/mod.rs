//! Verified store facts project into the same access check as Money.

pub(crate) mod apple;
pub(crate) mod play;
mod store;
pub(crate) use store::{active, record, void};

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

pub(crate) const APP_ID: &str = "fun.tryit.app";
const PASS_MS: i64 = 72 * 3_600_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Sku {
    PlusMonthly,
    PlusAnnual,
    FamilyMonthly,
    FamilyAnnual,
    Pass,
}

impl Sku {
    pub(crate) fn parse(sku: &str) -> Option<Self> {
        match sku {
            "tryit_plus_monthly" => Some(Self::PlusMonthly),
            "tryit_plus_annual" => Some(Self::PlusAnnual),
            "tryit_family_monthly" => Some(Self::FamilyMonthly),
            "tryit_family_annual" => Some(Self::FamilyAnnual),
            "tryit_3day_pass" => Some(Self::Pass),
            _ => None,
        }
    }

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::PlusMonthly => "tryit_plus_monthly",
            Self::PlusAnnual => "tryit_plus_annual",
            Self::FamilyMonthly => "tryit_family_monthly",
            Self::FamilyAnnual => "tryit_family_annual",
            Self::Pass => "tryit_3day_pass",
        }
    }

    fn family(self) -> bool {
        matches!(self, Self::FamilyMonthly | Self::FamilyAnnual)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum Ownership {
    Purchased,
    FamilyShared,
}

impl Ownership {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Purchased => "PURCHASED",
            Self::FamilyShared => "FAMILY_SHARED",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StoreError {
    Invalid,
    Unavailable,
    Conflict,
}

type Result<T> = std::result::Result<T, StoreError>;

pub(crate) struct Purchase {
    pub(crate) provider: &'static str,
    pub(crate) receipt_key: String,
    pub(crate) account: Option<Uuid>,
    pub(crate) family_app_transaction: Option<String>,
    pub(crate) sku: Sku,
    pub(crate) ownership: Ownership,
    pub(crate) starts: DateTime<Utc>,
    pub(crate) expires: DateTime<Utc>,
    pub(crate) observed: DateTime<Utc>,
    pub(crate) revoked: bool,
}

fn from_ms(ms: i64) -> Result<DateTime<Utc>> {
    DateTime::from_timestamp_millis(ms).ok_or(StoreError::Invalid)
}

fn pass_end(start_ms: i64) -> Result<DateTime<Utc>> {
    from_ms(start_ms.checked_add(PASS_MS).ok_or(StoreError::Invalid)?)
}
