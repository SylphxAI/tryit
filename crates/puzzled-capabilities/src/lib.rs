//! Imperative-shell capability services, storage/external adapters, shared
//! runtime infrastructure, and observability (ADR-169).
//!
//! Pure deterministic puzzle logic lives in `puzzled-core`; HTTP/ConnectRPC
//! routing, protobuf codegen, and process composition live in `puzzled-server`.

pub mod admin;
pub mod announcements;
pub mod billing;
pub mod daily_pipeline;
pub mod funnel;
pub mod gamification;
pub mod identity_access;
pub mod jobs;
pub mod metrics;
pub mod money;
pub mod observability;
pub mod puzzle_play;
pub mod shared;
pub mod stats;
pub mod store_iap;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
