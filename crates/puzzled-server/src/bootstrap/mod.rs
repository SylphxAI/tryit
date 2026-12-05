//! Composition root: app state, router, health, lifecycle.

mod compute_ticks;
mod connect_admin;
mod connect_announcements;
mod connect_billing;
mod connect_gamification;
mod connect_health;
mod connect_jobs;
mod connect_practice;
mod connect_preferences;
mod connect_puzzle;
mod connect_stats;
mod funnel_event;
pub(crate) mod guest_session;
mod health;
pub(crate) mod identity;
pub(crate) mod lifecycle;
pub(crate) mod native;
mod observability_test;
mod router;
mod signals_induce;
mod state;
mod write_limits;

pub use lifecycle::{
    drain_tasks, http_port, request_shutdown, shutdown_signal, spawn_startup_fill,
};
pub use router::router;
pub use state::AppState;
