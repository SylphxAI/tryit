use sqlx::PgPool;
use uuid::Uuid;

use crate::bootstrap::native;
use puzzled_capabilities::identity_access::adapters::guest_credentials::{
    lock_players, mint_cookie, token_hash, COOKIE, VERIFIED_GUEST_HEADER,
};

pub fn cookie_token(headers: &axum::http::HeaderMap) -> Option<&str> {
    let mut token = None;
    for value in headers.get_all(axum::http::header::COOKIE) {
        for pair in value.to_str().ok()?.split(';') {
            if let Some((name, value)) = pair.trim().split_once('=') {
                if name == COOKIE {
                    if token.is_some() {
                        return None;
                    }
                    token = Some(value);
                }
            }
        }
    }
    token
}

pub(crate) async fn attach_guest(
    axum::extract::State((pool, native_key)): axum::extract::State<(
        Option<PgPool>,
        Option<native::GuestKey>,
    )>,
    mut request: axum::http::Request<axum::body::Body>,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    request.headers_mut().remove(VERIFIED_GUEST_HEADER);
    if request.uri().path() == "/v1/guest/session" {
        return next.run(request).await;
    }
    // A signed subject that aliases a registered guest is not an account.
    if let (Some(pool), Ok(identity)) =
        (&pool, crate::bootstrap::identity::verify(request.headers()))
    {
        if let Ok(player) = Uuid::parse_str(&identity.user_id) {
            let result = async {
                let mut tx = pool.begin().await?;
                lock_players(&mut tx, vec![player]).await?;
                let collision: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM guest_credentials WHERE user_id = $1)",
                )
                .bind(player)
                .fetch_one(&mut *tx)
                .await?;
                tx.commit().await?;
                Ok::<_, sqlx::Error>(collision)
            }
            .await;
            match result {
                Ok(true) => return (axum::http::StatusCode::UNAUTHORIZED, axum::Json(serde_json::json!({"code":"unauthenticated", "message":"identity_required"}))).into_response(),
                Ok(false) => {},
                Err(_) => return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, axum::Json(serde_json::json!({"code":"internal", "message":"identity_store_failed"}))).into_response(),
            }
        }
    }
    let hash = if request.headers().contains_key(native::GUEST_HEADER) {
        let headers = request.headers();
        let mut tokens = headers.get_all(native::GUEST_HEADER).iter();
        let hash = tokens
            .next()
            .and_then(|v| v.to_str().ok())
            .and_then(|token| native_key.as_ref()?.verify(token));
        let adoption = request.uri().path() == "/v1/guest/adopt";
        if !native::nonambient(headers)
            || tokens.next().is_some()
            || (headers.contains_key(axum::http::header::AUTHORIZATION) && !adoption)
        {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                axum::Json(serde_json::json!({"message":"ambiguous_credentials"})),
            )
                .into_response();
        }
        let Some(hash) = hash else {
            return (
                axum::http::StatusCode::UNAUTHORIZED,
                axum::Json(serde_json::json!({"message":"guest_token_invalid"})),
            )
                .into_response();
        };
        Some(hash)
    } else {
        cookie_token(request.headers()).and_then(token_hash)
    };
    if let Some(hash) = hash {
        if let Ok(value) = hash.parse() {
            request.headers_mut().insert(VERIFIED_GUEST_HEADER, value);
        }
    }
    next.run(request).await
}

/// Bootstrap only issues or refreshes the browser cookie. Progress is admitted
/// separately through the credential registry, on the play and sign-in paths.
pub async fn session(headers: axum::http::HeaderMap) -> axum::response::Response {
    use axum::response::IntoResponse;
    let existing = cookie_token(&headers).filter(|token| token_hash(token).is_some());
    let Ok(cookie) = mint_cookie(existing) else {
        return axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(value) = cookie.parse::<axum::http::HeaderValue>() else {
        return axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let mut response =
        axum::Json(serde_json::json!({"issued": existing.is_none()})).into_response();
    response
        .headers_mut()
        .append(axum::http::header::SET_COOKIE, value);
    response
}

/// Admit only same-origin, empty-object bootstrap requests. A payload with
/// ownership metadata is refused even when the browser holds a valid cookie.
pub async fn bootstrap_guard(
    mut request: axum::http::Request<axum::body::Body>,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    if request.uri().path() != "/v1/guest/session" {
        return next.run(request).await;
    }
    let Ok(origin) = puzzled_capabilities::shared::public_origin::public_origin() else {
        return axum::http::StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    if !puzzled_capabilities::shared::public_origin::admits_browser(request.headers(), &origin) {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    }
    let body = std::mem::replace(request.body_mut(), axum::body::Body::empty());
    let Ok(bytes) = axum::body::to_bytes(body, 4096).await else {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    };
    if !matches!(serde_json::from_slice(&bytes), Ok(serde_json::Value::Object(fields)) if fields.is_empty())
    {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    }
    next.run(request).await
}
