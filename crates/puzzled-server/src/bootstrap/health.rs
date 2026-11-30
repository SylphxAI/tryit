//! Public liveness and readiness probes (not product capability proof).

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;

use super::lifecycle::shutting_down;

#[derive(Serialize)]
struct HealthBody {
    status: &'static str,
}

pub(super) async fn availability() -> Response {
    let (code, status) = if !shutting_down() {
        (StatusCode::OK, "ok")
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "not_ready")
    };
    (
        code,
        [(header::CACHE_CONTROL, "no-store")],
        Json(HealthBody { status }),
    )
        .into_response()
}
