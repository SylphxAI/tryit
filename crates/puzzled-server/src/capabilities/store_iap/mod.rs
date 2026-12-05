//! Verified store facts project into the same access check as Money.

pub(crate) mod apple;
pub(crate) mod play;

pub(crate) use puzzled_capabilities::store_iap::{
    active, from_ms, pass_end, record, void, Ownership, Purchase, Result, Sku, StoreError, APP_ID,
    PASS_MS,
};
