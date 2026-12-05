//! `POST /signals:induce`: the production check for quality signals
//!
//! With `Authorization: Bearer <SYLPHX_API_KEY>` it reports one induced issue
//! and answers 503, so the readback is deterministic: call it once and the
//! alert intake files one item; call it again within the hour and the
//! same fingerprint is a note on that item. It changes no data.
//!
//! Any other caller gets 404. The key is the same one `/observability/test`
//! uses (the environment's Access key, minted and injected by the platform).

use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use super::observability_test::{authorized, nonce};
use puzzled_capabilities::shared::signals::IssueSubject;

/// The fingerprint the induce route reports for one request body: the nonce
/// when it has one, else a fixed name. The nonce keeps calls distinguishable
/// (a repeated readback is a note on the same item) without free text.
pub(crate) fn subject(body: &[u8]) -> String {
    match nonce(body) {
        s if s.is_empty() => "induce".to_owned(),
        s => s,
    }
}

pub(crate) async fn signals_induce(headers: HeaderMap, body: Bytes) -> Response {
    let key = std::env::var("SYLPHX_API_KEY").ok();
    let header = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    if !authorized(header, key.as_deref()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mut response = StatusCode::SERVICE_UNAVAILABLE.into_response();
    response
        .extensions_mut()
        .insert(IssueSubject(subject(&body)));
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use puzzled_capabilities::shared::signals::{self, Kind};

    #[test]
    fn the_subject_comes_from_the_nonce_or_a_fixed_name() {
        assert_eq!(subject(br#"{"nonce":"qa-1"}"#), "qa-1");
        assert_eq!(subject(b"{}"), "induce");
        // The nonce already keeps word characters only, so the fingerprint
        // stays a valid event name whatever the body held.
        assert_eq!(
            signals::fingerprint(Kind::TurnFailed, &subject(br#"{"nonce":"qa<pad>"}"#)),
            "puzzled.issue.turn_failed.qapad"
        );
    }
}
