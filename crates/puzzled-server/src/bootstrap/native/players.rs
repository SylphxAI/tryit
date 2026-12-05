use axum::extract::{rejection::JsonRejection, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::Utc;
use puzzled_core::puzzle_play::{daily_time::product_day_key, game_slugs::all_game_slugs};
use serde::Deserialize;
use serde_json::json;

use super::{direct_account, error, fresh_account, nonambient, private, AppState, GUEST_HEADER};
use puzzled_capabilities::identity_access::adapters::guest_credentials::{
    self, VERIFIED_GUEST_HEADER,
};
use puzzled_capabilities::puzzle_play::adapters::game_sessions_db::adopt_guest_sessions;

pub(super) async fn today() -> Response {
    private(
        Json(json!({"dayKey": product_day_key(Utc::now()), "gameSlugs": all_game_slugs()}))
            .into_response(),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Empty {}

pub(super) async fn issue_guest(
    State(state): State<AppState>,
    headers: HeaderMap,
    payload: Result<Json<Empty>, JsonRejection>,
) -> Response {
    if !nonambient(&headers)
        || headers.contains_key(GUEST_HEADER)
        || headers.contains_key(axum::http::header::AUTHORIZATION)
        || payload.is_err()
    {
        return error(StatusCode::BAD_REQUEST, "anonymous_native_request_required");
    }
    let Some(token) = state
        .native
        .guest_key
        .as_ref()
        .and_then(super::GuestKey::issue)
    else {
        return error(
            StatusCode::SERVICE_UNAVAILABLE,
            "guest_issuance_unavailable",
        );
    };
    private(Json(json!({"guestToken": token})).into_response())
}

pub(super) async fn adopt_guest(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let identity = match direct_account(&headers) {
        Ok(identity) => identity,
        Err((status, message)) => return error(status, message),
    };
    let Some(hash) = headers
        .get(VERIFIED_GUEST_HEADER)
        .filter(|_| headers.contains_key(GUEST_HEADER))
        .and_then(|v| v.to_str().ok())
    else {
        return error(StatusCode::BAD_REQUEST, "guest_token_required");
    };
    let Some(pool) = &state.pool else {
        return error(
            StatusCode::SERVICE_UNAVAILABLE,
            "guest_adoption_unavailable",
        );
    };
    match guest_credentials::lookup_hash(pool, hash).await {
        Ok(Some(guest)) => {
            match adopt_guest_sessions(pool, &identity, &format!("guest_{guest}"), hash).await {
                Ok(moved) => {
                    private(Json(json!({"adopted": true, "movedSessions": moved})).into_response())
                }
                Err(refused) if refused == "identity_not_found" => {
                    error(StatusCode::CONFLICT, "guest_not_adoptable")
                }
                Err(_) => error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "guest_adoption_unavailable",
                ),
            }
        }
        Ok(None) => error(StatusCode::CONFLICT, "guest_not_adoptable"),
        Err(_) => error(
            StatusCode::SERVICE_UNAVAILABLE,
            "guest_adoption_unavailable",
        ),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ConfirmDeletion {
    confirm: String,
}

pub(super) async fn delete_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    payload: Result<Json<ConfirmDeletion>, JsonRejection>,
) -> Response {
    let identity = match direct_account(&headers) {
        Ok(identity) => identity,
        Err((status, message)) => return error(status, message),
    };
    let Ok(Json(body)) = payload else {
        return error(StatusCode::BAD_REQUEST, "confirmation_required");
    };
    if body.confirm != "DELETE" {
        return error(StatusCode::BAD_REQUEST, "confirmation_required");
    }
    // Revalidate the bearer against Auth rather than an introspection-cache
    // hit for this irreversible action. Auth suspends the identity and revokes
    // its sessions when it accepts the shared web/native privacy request.
    let Some(fresh) = fresh_account(&state, &headers)
        .await
        .filter(|fresh| fresh.user_id == identity.user_id)
    else {
        return error(StatusCode::UNAUTHORIZED, "reauthentication_required");
    };
    use connectrpc::ErrorCode;
    match super::super::connect_preferences::account_deletion::delete_confirmed(
        &state,
        fresh,
        &body.confirm,
    )
    .await
    {
        Ok(_) => private(
            (
                StatusCode::ACCEPTED,
                Json(json!({"playerDataErased": true, "identityDeletionAccepted": true})),
            )
                .into_response(),
        ),
        Err(err) => match err.code {
            ErrorCode::FailedPrecondition => {
                error(StatusCode::CONFLICT, "cancel_subscription_first")
            }
            ErrorCode::Unavailable => error(
                StatusCode::SERVICE_UNAVAILABLE,
                "account_deletion_unavailable",
            ),
            _ => error(StatusCode::INTERNAL_SERVER_ERROR, "account_deletion_failed"),
        },
    }
}
