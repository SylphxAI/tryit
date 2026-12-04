//! Canonical `sylphx.wide_event.v1` structured JSON observability & W3C `traceparent`
//! propagation (`org:standards/rd-ops-interfaces-telemetry-money-and-sre-paper` §9).
//!
//! - Emits ONE structured JSON wide event per HTTP request with causal spine,
//!   high-cardinality execution fields, and explicit degraded-dependency causality.
//! - Emits ONE brand-free opaque `x-request-id` (1:1 mapped to `trace_id`) on
//!   HTTP responses; NEVER emits `Server-Timing` or internal timing headers.
//! - Propagates W3C `traceparent` strictly to allowlisted first-party origins
//!   (`*.sylphx.com`, `*.tryit.fun`) — never to third-party origins.

use std::cell::RefCell;
use std::sync::OnceLock;
use std::time::Instant;

use axum::body::Body;
use axum::extract::MatchedPath;
use axum::http::{HeaderValue, Request};
use axum::middleware::Next;
use axum::response::Response;
use tracing_subscriber::prelude::*;

pub const SCHEMA: &str = "sylphx.wide_event.v1";
pub const SERVICE: &str = "tryit";
const MAX_REASON_CHARS: usize = 256;

#[derive(Debug, Clone)]
struct RequestTelemetry {
    trace_id: String,
    span_id: String,
    route_template: String,
    sampled: bool,
    error_code: Option<String>,
    error_reason: Option<String>,
    upstream_status: Option<u16>,
}

tokio::task_local! {
    static TELEMETRY: RefCell<RequestTelemetry>;
}

/// Install the structured JSON `tracing_subscriber` used by `puzzled-server`.
pub fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .json()
                .flatten_event(true)
                .with_current_span(false)
                .with_span_list(false)
                .with_filter(filter),
        )
        .init();
}

/// Environment identifier (`SYLPHX_ENVIRONMENT_TYPE`, fallback `PUZZLED_ENV`).
pub fn env_name() -> &'static str {
    static ENV: OnceLock<String> = OnceLock::new();
    ENV.get_or_init(|| {
        std::env::var("SYLPHX_ENVIRONMENT_TYPE")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| {
                std::env::var("PUZZLED_ENV")
                    .ok()
                    .filter(|v| !v.trim().is_empty())
            })
            .unwrap_or_else(|| "unknown".to_owned())
    })
}

/// Deployed commit SHA (`SYLPHX_GIT_COMMIT_SHA`), or `"unknown"`.
pub fn release_sha() -> &'static str {
    static SHA: OnceLock<String> = OnceLock::new();
    SHA.get_or_init(|| {
        std::env::var("SYLPHX_GIT_COMMIT_SHA")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "unknown".to_owned())
    })
}

fn ts_utc_now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn random_hex<const N: usize>() -> String {
    let mut bytes = [0u8; N];
    if getrandom::fill(&mut bytes).is_err() {
        let nanos = chrono::Utc::now()
            .timestamp_nanos_opt()
            .unwrap_or_default()
            .to_le_bytes();
        for (idx, b) in bytes.iter_mut().enumerate() {
            *b = nanos[idx % nanos.len()] ^ ((idx as u8).wrapping_mul(31));
        }
    }
    if bytes.iter().all(|&b| b == 0) {
        bytes[N - 1] = 1;
    }
    let mut out = String::with_capacity(N * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn is_lower_hex(s: &str, expected_len: usize) -> bool {
    s.len() == expected_len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && s.bytes().any(|b| b != b'0')
}

/// Parse W3C `traceparent` (`00-<32hex>-<16hex>-<2hex>`).
pub fn parse_traceparent(raw: &str) -> Option<(String, String, bool)> {
    let trimmed = raw.trim();
    let mut parts = trimmed.split('-');
    let version = parts.next()?;
    let trace_id = parts.next()?;
    let parent_span_id = parts.next()?;
    let flags = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if version != "00" || !is_lower_hex(trace_id, 32) || !is_lower_hex(parent_span_id, 16) {
        return None;
    }
    if flags.len() != 2
        || !flags
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    let flag_byte = u8::from_str_radix(flags, 16).ok()?;
    Some((
        trace_id.to_owned(),
        parent_span_id.to_owned(),
        (flag_byte & 0x01) != 0,
    ))
}

/// Format W3C `traceparent`.
#[must_use]
pub fn format_traceparent(trace_id: &str, span_id: &str, sampled: bool) -> String {
    format!(
        "00-{trace_id}-{span_id}-{}",
        if sampled { "01" } else { "00" }
    )
}

/// Current request's 32-hex `trace_id`, if inside an observed HTTP request.
#[must_use]
pub fn current_trace_id() -> Option<String> {
    TELEMETRY.try_with(|t| t.borrow().trace_id.clone()).ok()
}

/// Current request's 16-hex `span_id`, if inside an observed HTTP request.
#[must_use]
pub fn current_span_id() -> Option<String> {
    TELEMETRY.try_with(|t| t.borrow().span_id.clone()).ok()
}

fn current_route_template() -> Option<String> {
    TELEMETRY
        .try_with(|t| t.borrow().route_template.clone())
        .ok()
}

fn current_upstream_status() -> Option<u16> {
    TELEMETRY.try_with(|t| t.borrow().upstream_status).ok()?
}

/// Current request's W3C `traceparent`, if inside an observed HTTP request.
#[must_use]
pub fn current_traceparent() -> Option<String> {
    TELEMETRY
        .try_with(|t| {
            let t = t.borrow();
            format_traceparent(&t.trace_id, &t.span_id, t.sampled)
        })
        .ok()
}

/// True ONLY for allowlisted first-party origins (`*.sylphx.com`, `*.tryit.fun` over HTTPS).
/// Loopback HTTP is additionally admitted strictly under `#[cfg(test)]` for local stub servers.
#[must_use]
pub fn is_first_party_origin(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    if parsed.scheme() == "https" {
        return host == "sylphx.com"
            || host.ends_with(".sylphx.com")
            || host == "tryit.fun"
            || host.ends_with(".tryit.fun");
    }
    #[cfg(test)]
    if parsed.scheme() == "http"
        && matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1" | "[::1]")
    {
        return true;
    }
    false
}

/// W3C `traceparent` header value strictly when `url` is an allowlisted first-party origin.
#[must_use]
pub fn traceparent_for_url(url: &str) -> Option<String> {
    if !is_first_party_origin(url) {
        return None;
    }
    current_traceparent()
}

/// Attach `traceparent` to a `reqwest::RequestBuilder` iff `url` is an allowlisted first-party origin.
pub fn attach_traceparent(builder: reqwest::RequestBuilder, url: &str) -> reqwest::RequestBuilder {
    if let Some(tp) = traceparent_for_url(url) {
        builder.header("traceparent", tp)
    } else {
        builder
    }
}

/// Record an upstream HTTP status code on the active request wide event.
/// Preserves the first non-2xx upstream status so error causality is never masked by a later 200.
pub fn record_upstream_status(status: u16) {
    let _ = TELEMETRY.try_with(|cell| {
        let mut t = cell.borrow_mut();
        match t.upstream_status {
            Some(prev) if prev >= 400 && status < 400 => {}
            _ => t.upstream_status = Some(status),
        }
    });
}

fn clean_reason(reason: &str) -> String {
    crate::observability::scrub(reason)
        .chars()
        .take(MAX_REASON_CHARS)
        .collect()
}

/// Record structured error causality (`error_code`, scrubbed `error_reason`, `upstream_status`)
/// onto the active request wide event.
pub fn record_error(
    error_code: impl Into<String>,
    error_reason: impl Into<String>,
    upstream_status: Option<u16>,
) {
    let code = error_code.into();
    let reason = clean_reason(&error_reason.into());
    if let Some(status) = upstream_status {
        record_upstream_status(status);
    }
    let _ = TELEMETRY.try_with(|cell| {
        let mut t = cell.borrow_mut();
        if t.error_code.is_none() {
            t.error_code = Some(code);
            t.error_reason = Some(reason);
        }
    });
}

fn money_error_status(error: &crate::capabilities::money::MoneyError) -> Option<u16> {
    match error {
        crate::capabilities::money::MoneyError::Refused { status, .. } => Some(*status),
        crate::capabilities::money::MoneyError::Unavailable(msg) => msg
            .strip_prefix("money answered ")
            .and_then(|rest| rest.split(':').next())
            .and_then(|digits| digits.trim().parse::<u16>().ok())
            .or_else(|| {
                msg.split_whitespace()
                    .next()
                    .filter(|tok| tok.len() == 3)
                    .and_then(|tok| tok.parse::<u16>().ok())
                    .filter(|&code| (100..=599).contains(&code))
            }),
    }
}

/// Explicitly record and emit structured wide-event telemetry when a Money call fails
/// instead of silently swallowing the failure.
pub fn record_money_failure(
    error_code: &'static str,
    error: &crate::capabilities::money::MoneyError,
) {
    let upstream_status = money_error_status(error).or_else(current_upstream_status);
    let error_reason = clean_reason(&error.to_string());
    record_error(error_code, &error_reason, upstream_status);
    let trace_id = current_trace_id().unwrap_or_else(random_hex::<16>);
    let span_id = current_span_id().unwrap_or_else(random_hex::<8>);
    let route_template = current_route_template().unwrap_or_else(|| "background".to_owned());
    let ts_utc = ts_utc_now();
    tracing::warn!(
        target: "sylphx.wide_event.v1",
        schema = SCHEMA,
        ts_utc = %ts_utc,
        trace_id = %trace_id,
        span_id = %span_id,
        service = SERVICE,
        env = env_name(),
        release_sha = release_sha(),
        route_template = %route_template,
        error_code,
        error_reason = %error_reason,
        upstream_status = upstream_status.map(i64::from),
        weight = 1.0_f32,
        "money dependency degraded"
    );
}

/// Explicitly record a non-error degraded Money state anomaly (for example a missing
/// expected field despite a flag) onto the wide event and structured log stream.
pub fn record_money_anomaly(error_code: &'static str, error_reason: &str) {
    let reason = clean_reason(error_reason);
    record_error(error_code, &reason, None);
    let trace_id = current_trace_id().unwrap_or_else(random_hex::<16>);
    let span_id = current_span_id().unwrap_or_else(random_hex::<8>);
    let route_template = current_route_template().unwrap_or_else(|| "background".to_owned());
    let ts_utc = ts_utc_now();
    tracing::warn!(
        target: "sylphx.wide_event.v1",
        schema = SCHEMA,
        ts_utc = %ts_utc,
        trace_id = %trace_id,
        span_id = %span_id,
        service = SERVICE,
        env = env_name(),
        release_sha = release_sha(),
        route_template = %route_template,
        error_code,
        error_reason = %reason,
        weight = 1.0_f32,
        "money anomaly"
    );
}

fn is_connect_rpc_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("/puzzled.v1.") else {
        return false;
    };
    let Some((service, method)) = rest.split_once('/') else {
        return false;
    };
    !service.is_empty()
        && !method.is_empty()
        && !method.contains('/')
        && service.len() <= 64
        && method.len() <= 64
        && service
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
        && method
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Resolve PII-free route template for Axum matched routes and ConnectRPC fallback paths.
#[must_use]
pub fn route_template(request: &Request<Body>) -> String {
    if let Some(matched) = request.extensions().get::<MatchedPath>() {
        return matched
            .as_str()
            .split(['?', '#'])
            .next()
            .unwrap_or("unmatched")
            .to_owned();
    }
    let path = request.uri().path();
    if is_connect_rpc_path(path) {
        return path.to_owned();
    }
    "unmatched".to_owned()
}

/// Axum middleware emitting ONE canonical `sylphx.wide_event.v1` JSON event per HTTP request
/// and setting brand-free `x-request-id` (1:1 mapped to `trace_id`) with zero `Server-Timing`.
pub async fn observe(request: Request<Body>, next: Next) -> Response {
    let start = Instant::now();
    let method = request.method().as_str().to_owned();
    let route = route_template(&request);
    let incoming_tp = request
        .headers()
        .get("traceparent")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_traceparent);
    let (trace_id, parent_span_id, sampled) = match incoming_tp {
        Some((tid, psid, sampled)) => (tid, Some(psid), sampled),
        None => (random_hex::<16>(), None, true),
    };
    let span_id = random_hex::<8>();
    let telemetry = RequestTelemetry {
        trace_id: trace_id.clone(),
        span_id: span_id.clone(),
        route_template: route.clone(),
        sampled,
        error_code: None,
        error_reason: None,
        upstream_status: None,
    };

    TELEMETRY
        .scope(RefCell::new(telemetry), async move {
            let mut response = next.run(request).await;
            // Zero-Knowledge public edge invariant: never emit Server-Timing headers.
            response.headers_mut().remove("server-timing");
            if let Ok(req_id) = HeaderValue::from_str(&trace_id) {
                response.headers_mut().insert("x-request-id", req_id);
            }
            let status_code = response.status().as_u16();
            let latency_ms = (start.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
            let (error_code, error_reason, upstream_status) = TELEMETRY.with(|cell| {
                let t = cell.borrow();
                (
                    t.error_code.clone(),
                    t.error_reason.clone(),
                    t.upstream_status,
                )
            });
            let (error_code, error_reason) = match error_code {
                Some(code) => (Some(code), error_reason),
                None if status_code >= 400 => (
                    Some(format!("http_{status_code}")),
                    Some(
                        response
                            .status()
                            .canonical_reason()
                            .unwrap_or("http_error")
                            .to_owned(),
                    ),
                ),
                None => (None, None),
            };
            let ts_utc = ts_utc_now();
            tracing::info!(
                target: "sylphx.wide_event.v1",
                schema = SCHEMA,
                ts_utc = %ts_utc,
                trace_id = %trace_id,
                span_id = %span_id,
                parent_span_id = parent_span_id.as_deref().unwrap_or(""),
                request_id = %trace_id,
                service = SERVICE,
                env = env_name(),
                env_id = env_name(),
                release_sha = release_sha(),
                http_method = %method,
                route_template = %route,
                status_code,
                error_code = error_code.as_deref().unwrap_or(""),
                error_reason = error_reason.as_deref().unwrap_or(""),
                latency_ms,
                upstream_status = upstream_status.map(i64::from),
                weight = 1.0_f32,
                "http_request"
            );
            response
        })
        .await
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::http::StatusCode;
    use axum::routing::{get, post};
    use axum::Router;
    use serde_json::Value;
    use tower::ServiceExt;

    use super::*;

    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Capture {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn traceparent_parsing_and_first_party_allowlist_fail_closed() {
        let valid = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
        assert_eq!(
            parse_traceparent(valid),
            Some((
                "4bf92f3577b34da6a3ce929d0e0e4736".to_owned(),
                "00f067aa0ba902b7".to_owned(),
                true
            ))
        );
        for bad in [
            "",
            "01-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
            "00-00000000000000000000000000000000-00f067aa0ba902b7-01",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01",
            "00-4BF92F3577B34DA6A3CE929D0E0E4736-00f067aa0ba902b7-01",
            "00-short-00f067aa0ba902b7-01",
        ] {
            assert!(parse_traceparent(bad).is_none(), "should reject {bad}");
        }

        assert!(is_first_party_origin("https://api.sylphx.com/v1/money"));
        assert!(is_first_party_origin(
            "https://api.identity.sylphx.com/v1/sessions/current"
        ));
        assert!(is_first_party_origin(
            "https://tryit.fun/api/attribution/conversions"
        ));
        assert!(is_first_party_origin("https://staging.tryit.fun/healthz"));
        for forbidden in [
            "http://api.sylphx.com/v1/money",
            "https://evil-sylphx.com/v1/money",
            "https://api.sylphx.com.evil.test/v1/money",
            "https://androidpublisher.googleapis.com/v3/applications",
            "https://fcm.googleapis.com/fcm/send",
            "not-a-url",
        ] {
            assert!(
                !is_first_party_origin(forbidden),
                "must refuse third-party or plaintext origin: {forbidden}"
            );
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn middleware_emits_canonical_json_wide_event_propagates_trace_and_strips_server_timing()
    {
        let cap = Capture::default();
        let writer = cap.clone();
        let sub = tracing_subscriber::registry().with(
            tracing_subscriber::fmt::layer()
                .json()
                .flatten_event(true)
                .with_current_span(false)
                .with_span_list(false)
                .with_writer(move || writer.clone()),
        );
        let _guard = tracing::subscriber::set_default(sub);

        let synthetic_secret = ["sk", "live", "fixture123456"].join("_");
        let reason_with_secret = format!("token {synthetic_secret} failed");
        let app = Router::new()
            .route(
                "/v1/items/{id}",
                get({
                    let reason_with_secret = reason_with_secret.clone();
                    move || {
                        let reason_with_secret = reason_with_secret.clone();
                        async move {
                            record_error("money_catalog_failed", &reason_with_secret, Some(503));
                            let mut res = Response::new(Body::from("ok"));
                            res.headers_mut()
                                .insert("server-timing", HeaderValue::from_static("db;dur=9.9"));
                            res
                        }
                    }
                }),
            )
            .fallback_service(post(|| async {
                let first_party = traceparent_for_url("https://api.sylphx.com/v1/test");
                let third_party = traceparent_for_url("https://third-party.example/collect");
                assert!(first_party.is_some());
                assert!(third_party.is_none());
                (StatusCode::OK, first_party.unwrap_or_default())
            }))
            .layer(axum::middleware::from_fn(observe));

        let req = Request::builder()
            .method("GET")
            .uri("/v1/items/secret-42")
            .header(
                "traceparent",
                "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
            )
            .header("x-puzzled-verification", "1")
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert!(res.headers().get("server-timing").is_none());
        assert_eq!(
            res.headers()
                .get("x-request-id")
                .and_then(|v| v.to_str().ok()),
            Some("4bf92f3577b34da6a3ce929d0e0e4736")
        );

        let connect_req = Request::builder()
            .method("POST")
            .uri("/puzzled.v1.BillingService/GetSubscription")
            .header(
                "traceparent",
                "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
            )
            .body(Body::from("{}"))
            .unwrap();
        let connect_res = app.oneshot(connect_req).await.unwrap();
        let tp_body = axum::body::to_bytes(connect_res.into_body(), 1024)
            .await
            .unwrap();
        let tp_str = std::str::from_utf8(&tp_body).unwrap();
        assert!(tp_str.starts_with("00-4bf92f3577b34da6a3ce929d0e0e4736-"));

        let raw = String::from_utf8(cap.0.lock().unwrap().clone()).unwrap();
        let events: Vec<Value> = raw
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|v| v.get("schema").and_then(Value::as_str) == Some(SCHEMA))
            .collect();
        assert_eq!(events.len(), 2, "{raw}");

        let first = &events[0];
        assert_eq!(first["schema"], "sylphx.wide_event.v1");
        assert_eq!(first["service"], "tryit");
        assert_eq!(first["trace_id"], "4bf92f3577b34da6a3ce929d0e0e4736");
        assert_eq!(first["parent_span_id"], "00f067aa0ba902b7");
        assert_eq!(first["route_template"], "/v1/items/{id}");
        assert_eq!(first["status_code"], 200);
        assert_eq!(first["error_code"], "money_catalog_failed");
        assert_eq!(first["upstream_status"], 503);
        assert!(first["ts_utc"].as_str().is_some_and(|s| s.ends_with('Z')));
        assert!(first["span_id"].as_str().is_some_and(|s| s.len() == 16));
        assert!(first["env"].as_str().is_some());
        assert!(first["release_sha"].as_str().is_some());
        assert!(first["latency_ms"].as_f64().is_some());
        assert!(
            !first["error_reason"]
                .as_str()
                .unwrap_or_default()
                .contains(&synthetic_secret),
            "secret must be scrubbed from error_reason: {first}"
        );

        let second = &events[1];
        assert_eq!(
            second["route_template"],
            "/puzzled.v1.BillingService/GetSubscription"
        );
    }
}
