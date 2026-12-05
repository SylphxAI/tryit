//! Native clients use the same Rust authority as the web. No browser cookies
//! or client-controlled identity, dates, entitlements, or ranked timers.

mod iap;
mod links;
mod players;
mod timing;
pub(crate) use timing::{elapsed, start_timer};
#[cfg(test)]
mod tests;

use axum::http::header::{AUTHORIZATION, COOKIE, ORIGIN, USER_AGENT};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::json;
use sha2::{Digest, Sha256};

use super::AppState;
use crate::capabilities::identity_access::adapters::{
    auth_session, platform_jwt::VerifiedIdentity,
};

use crate::capabilities::store_iap::{apple::Apple, play::Play, APP_ID};
pub(crate) const GUEST_HEADER: &str = "x-tryit-guest-token";

#[derive(Clone)]
pub(crate) struct GuestKey(Vec<u8>);

impl GuestKey {
    fn parse(value: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(value).ok()?;
        (bytes.len() >= 32).then_some(Self(bytes))
    }

    fn mac(&self, raw: &[u8]) -> Option<Hmac<Sha256>> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.0).ok()?;
        mac.update(b"tryit-native-guest-v1\0");
        mac.update(raw);
        Some(mac)
    }

    fn issue(&self) -> Option<String> {
        let mut raw = [0; 32];
        getrandom::fill(&mut raw).ok()?;
        let signature = self.mac(&raw)?.finalize().into_bytes();
        Some(format!(
            "v1.{}.{}",
            URL_SAFE_NO_PAD.encode(raw),
            URL_SAFE_NO_PAD.encode(signature)
        ))
    }

    pub(crate) fn verify(&self, token: &str) -> Option<String> {
        // Bound decoding work and require canonical v1 token framing.
        if token.len() != 90 {
            return None;
        }
        let (raw, mac) = token.strip_prefix("v1.")?.split_once('.')?;
        let raw = URL_SAFE_NO_PAD.decode(raw).ok()?;
        let mac = URL_SAFE_NO_PAD.decode(mac).ok()?;
        if raw.len() != 32 || self.mac(&raw)?.verify_slice(&mac).is_err() {
            return None;
        }
        let mut fingerprint = Sha256::new();
        fingerprint.update(b"tryit-native-guest-v1\0");
        fingerprint.update(raw);
        Some(URL_SAFE_NO_PAD.encode(fingerprint.finalize()))
    }
}

#[derive(Clone)]
pub(crate) struct NativeConfig {
    pub(crate) guest_key: Option<GuestKey>,
    links: links::Links,
    apple: Option<Apple>,
    play: Option<Play>,
}

impl NativeConfig {
    pub(crate) fn from_env() -> Self {
        Self {
            guest_key: std::env::var("TRYIT_NATIVE_GUEST_KEY")
                .ok()
                .and_then(|v| GuestKey::parse(&v)),
            links: links::Links::from_settings(|name| std::env::var(name).ok()),
            apple: Apple::from_settings(|name| std::env::var(name).ok()),
            play: Play::from_settings(|name| std::env::var(name).ok()),
        }
    }
}

pub(super) fn player_routes() -> Router<AppState> {
    Router::new()
        .route("/v1/daily", get(players::today))
        .route("/v1/guest/native-session", post(players::issue_guest))
        .route("/v1/guest/adopt", post(players::adopt_guest))
        .route("/v1/account", delete(players::delete_account))
        .route("/v1/iap/account", get(iap::account))
        .route("/v1/iap/apple/verify", post(iap::apple_verify))
        .route("/v1/iap/google/verify", post(iap::google_verify))
        .route("/v1/iap/restore", post(iap::restore))
}

pub(super) fn public_routes(state: AppState) -> Router {
    Router::new()
        .route("/.well-known/apple-app-site-association", get(links::apple))
        .route("/.well-known/assetlinks.json", get(links::android))
        .route("/v1/iap/apple/notifications", post(iap::apple_notification))
        .route("/v1/iap/google/rtdn", post(iap::google_rtdn))
        .with_state(state)
}

fn error(status: StatusCode, message: &'static str) -> Response {
    (status, Json(json!({"message": message}))).into_response()
}

fn private(mut response: Response) -> Response {
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

/// The two native credential types are nonambient. Browser provenance never
/// gets upgraded into a native request by synthesizing Origin or Fetch headers.
pub(crate) fn nonambient(headers: &HeaderMap) -> bool {
    !headers.contains_key(COOKIE)
        && !headers.contains_key(ORIGIN)
        && !headers
            .keys()
            .any(|name| name.as_str().starts_with("sec-fetch-"))
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    if !nonambient(headers) || headers.get_all(AUTHORIZATION).iter().count() != 1 {
        return None;
    }
    let token = headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")?;
    (token.starts_with(auth_session::SESSION_PREFIX) && token.len() <= 2048).then_some(token)
}

pub(crate) fn ranked(headers: &HeaderMap) -> bool {
    nonambient(headers) && (
        bearer(headers).is_some() && auth_session::verified_identity(headers).is_some()
        || headers.contains_key(GUEST_HEADER) && headers.contains_key(
            puzzled_capabilities::identity_access::adapters::guest_credentials::VERIFIED_GUEST_HEADER,
        )
    )
}

type Refusal = (StatusCode, &'static str);

fn direct_account(headers: &HeaderMap) -> Result<VerifiedIdentity, Refusal> {
    let identity = bearer(headers)
        .and_then(|_| auth_session::verified_identity(headers))
        .ok_or((StatusCode::UNAUTHORIZED, "auth_bearer_required"))?;
    if identity.is_delegated() {
        return Err((StatusCode::FORBIDDEN, "direct_account_required"));
    }
    Ok(identity)
}

async fn fresh_account(state: &AppState, headers: &HeaderMap) -> Option<VerifiedIdentity> {
    state
        .auth
        .fetch(
            bearer(headers)?,
            headers
                .get(USER_AGENT)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default(),
        )
        .await
        .filter(|identity| !identity.is_delegated())
}
