//! HTTP router composition root.
//!
//! Gameplay uses the same Connect services on native and web. Versioned
//! native bootstrap and provider callbacks enter through narrow HTTP routes.
//! Every 5xx is captured into Sylphx Observability.

use axum::routing::{get, post};
use axum::Router;

use super::compute_ticks::{
    audit_retention_tick, daily_puzzles_tick, daily_reminders_tick, metrics_tick,
    tryit_conversions_tick, AUDIT_RETENTION_PATH, DAILY_PUZZLES_PATH, DAILY_REMINDERS_PATH,
    METRICS_PATH, TRYIT_CONVERSIONS_PATH,
};
use super::connect_admin::{admin_connect_service, METRICS_REPORT_PATH};
use super::connect_announcements::announcement_connect_service;
use super::connect_billing::billing_connect_service;
use super::connect_gamification::gamification_connect_service;
use super::connect_health::health_connect_service;
use super::connect_jobs::jobs_connect_service;
use super::connect_preferences::preferences_connect_service;
use super::connect_puzzle::puzzle_connect_service;
use super::connect_stats::stats_connect_service;
use super::funnel_event::funnel_connect_service;
use super::health::{availability, liveness};
use super::observability_test::observability_test;
use super::state::AppState;
use crate::capabilities::identity_access::adapters::auth_session::attach_auth_session;

pub fn router(state: AppState) -> Router {
    let connect = connectrpc::Router::new()
        .add_service(admin_connect_service(state.clone()))
        .add_service(announcement_connect_service(state.clone()))
        .add_service(billing_connect_service(state.clone()))
        .add_service(gamification_connect_service(state.clone()))
        .add_service(health_connect_service(state.clone()))
        .add_service(funnel_connect_service(state.clone()))
        .add_service(jobs_connect_service(state.clone()))
        .add_service(preferences_connect_service(state.clone()))
        .add_service(puzzle_connect_service(state.clone()))
        .add_service(stats_connect_service(state.clone()))
        ;
    let connect = super::write_limits::configure(connect).into_axum_service();

    let state_for_public = state.clone();
    let auth = state.auth.clone();
    let guest_pool = state.pool.clone();
    Router::new()
        .merge(super::native::player_routes())
        .route(
            "/v1/guest/session",
            post(crate::capabilities::identity_access::adapters::guest_credentials::session),
        )
        .route(METRICS_PATH, post(metrics_tick))
        .route(DAILY_PUZZLES_PATH, post(daily_puzzles_tick))
        .route(AUDIT_RETENTION_PATH, post(audit_retention_tick))
        .route(DAILY_REMINDERS_PATH, post(daily_reminders_tick))
        .route(TRYIT_CONVERSIONS_PATH, post(tryit_conversions_tick))
        .route("/observability/test", post(observability_test))
        .route(
            "/signals:induce",
            post(super::signals_induce::signals_induce),
        )
        .with_state(state)
        .fallback_service(connect.clone())
        .layer(axum::middleware::from_fn_with_state(
            super::write_limits::Budget::default(),
            super::write_limits::admit,
        ))
        .layer(axum::middleware::from_fn_with_state(
            (guest_pool, state_for_public.native.guest_key.clone()),
            crate::capabilities::identity_access::adapters::guest_credentials::attach_guest,
        ))
        // Sylphx Auth end-user sessions are checked once, before any service.
        .layer(axum::middleware::from_fn_with_state(
            auth,
            attach_auth_session,
        ))
        .layer(axum::middleware::from_fn(
            crate::capabilities::identity_access::adapters::guest_credentials::bootstrap_guard,
        ))
        // This exact RPC verifies a direct Auth principal without materializing
        // a player or consulting guest credentials, even for an admin.
        .route_service(METRICS_REPORT_PATH, connect)
        .merge(super::native::public_routes(state_for_public))
        // Platform readiness must not pass through request identity middleware,
        // which can itself use the request pool when credentials are supplied.
        .route("/readyz", get(availability))
        .route("/healthz", get(liveness))
        .layer(axum::middleware::from_fn(
            crate::observability::capture_server_errors,
        ))
        // Quality signals: a 5xx is one
        // `puzzled.issue.turn_failed.<route>` line, a user-mutating RPC one
        // `puzzled.user.write.ok|failed` journey line. Outside the capturer so
        // it sees every response, including a captured error's.
        .layer(axum::middleware::from_fn(crate::shared::signals::observe))
        .layer(axum::middleware::from_fn(
            crate::shared::verification_timing::observe,
        ))
}
