use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::PgPool;
use uuid::Uuid;

use super::{direct_account, error, private, AppState};
use crate::capabilities::{
    billing,
    store_iap::{
        self,
        apple::Apple,
        play::{Play, Publisher, VerifiedPlay},
        Ownership, StoreError, APP_ID,
    },
};

type Result<T> = std::result::Result<T, StoreError>;

fn refusal(err: StoreError) -> Response {
    match err {
        StoreError::Invalid => error(StatusCode::BAD_REQUEST, "store_proof_invalid"),
        StoreError::Unavailable => error(
            StatusCode::SERVICE_UNAVAILABLE,
            "store_verification_unavailable",
        ),
        StoreError::Conflict => error(StatusCode::CONFLICT, "store_account_mismatch"),
    }
}

fn player(headers: &HeaderMap) -> std::result::Result<Uuid, super::Refusal> {
    Uuid::parse_str(&direct_account(headers)?.user_id)
        .map_err(|_| (StatusCode::UNAUTHORIZED, "auth_bearer_required"))
}

pub(super) async fn account(headers: HeaderMap) -> Response {
    match player(&headers) {
        Ok(id) => private(Json(json!({"purchaseAccountId": id})).into_response()),
        Err((status, message)) => error(status, message),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct AppleProof {
    signed_transaction: String,
    signed_app_transaction: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct GoogleProof {
    purchase_token: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Restore {
    #[serde(default)]
    apple: Vec<AppleProof>,
    #[serde(default)]
    google: Vec<GoogleProof>,
}

async fn project_apple(
    pool: &PgPool,
    verifier: &Apple,
    caller: Uuid,
    proof: AppleProof,
) -> Result<()> {
    let now = Utc::now();
    let purchase = verifier.transaction(&proof.signed_transaction, now)?;
    let family_proven = match purchase.ownership {
        Ownership::FamilyShared => {
            verifier.family_proof(
                proof
                    .signed_app_transaction
                    .as_deref()
                    .ok_or(StoreError::Invalid)?,
                &purchase,
                now,
            )?;
            true
        }
        Ownership::Purchased => false,
    };
    store_iap::record(pool, &purchase, Some(caller), family_proven, None).await
}

async fn project_google(
    pool: &PgPool,
    verifier: &Play,
    caller: Option<Uuid>,
    proof: GoogleProof,
) -> Result<()> {
    let VerifiedPlay {
        purchase,
        ack,
        replaces,
    } = verifier.verify(&proof.purchase_token, Utc::now()).await?;
    store_iap::record(pool, &purchase, caller, false, replaces.as_deref()).await?;
    if ack && caller.is_some() {
        verifier
            .acknowledge(&proof.purchase_token, purchase.sku.code())
            .await?;
    }
    Ok(())
}

async fn entitlement(state: &AppState, pool: &PgPool, player: Uuid) -> Response {
    match billing::service::access(pool, state.money.as_ref(), &player.to_string()).await {
        Ok(entitlement) => private(Json(json!({"entitled": entitlement.entitled})).into_response()),
        Err(_) => refusal(StoreError::Unavailable),
    }
}

pub(super) async fn apple_verify(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(proof): Json<AppleProof>,
) -> Response {
    let caller = match player(&headers) {
        Ok(caller) => caller,
        Err((status, message)) => return error(status, message),
    };
    let (Some(pool), Some(verifier)) = (&state.pool, &state.native.apple) else {
        return refusal(StoreError::Unavailable);
    };
    match project_apple(pool, verifier, caller, proof).await {
        Ok(()) => entitlement(&state, pool, caller).await,
        Err(err) => refusal(err),
    }
}

pub(super) async fn google_verify(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(proof): Json<GoogleProof>,
) -> Response {
    let caller = match player(&headers) {
        Ok(caller) => caller,
        Err((status, message)) => return error(status, message),
    };
    let (Some(pool), Some(verifier)) = (&state.pool, &state.native.play) else {
        return refusal(StoreError::Unavailable);
    };
    match project_google(pool, verifier, Some(caller), proof).await {
        Ok(()) => entitlement(&state, pool, caller).await,
        Err(err) => refusal(err),
    }
}

pub(super) async fn restore(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(proofs): Json<Restore>,
) -> Response {
    let caller = match player(&headers) {
        Ok(caller) => caller,
        Err((status, message)) => return error(status, message),
    };
    let Some(pool) = &state.pool else {
        return refusal(StoreError::Unavailable);
    };
    if proofs.apple.len() + proofs.google.len() > 25 {
        return error(StatusCode::BAD_REQUEST, "too_many_store_proofs");
    }
    // Receipt-level retries are safe; one malformed proof doesn't steal another
    // purchase, and a client can restore each platform independently.
    for proof in proofs.apple {
        let Some(verifier) = &state.native.apple else {
            return refusal(StoreError::Unavailable);
        };
        if let Err(err) = project_apple(pool, verifier, caller, proof).await {
            return refusal(err);
        }
    }
    for proof in proofs.google {
        let Some(verifier) = &state.native.play else {
            return refusal(StoreError::Unavailable);
        };
        if let Err(err) = project_google(pool, verifier, Some(caller), proof).await {
            return refusal(err);
        }
    }
    entitlement(&state, pool, caller).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AppleNotification {
    signed_payload: String,
}

pub(super) async fn apple_notification(
    State(state): State<AppState>,
    Json(body): Json<AppleNotification>,
) -> Response {
    let (Some(pool), Some(verifier)) = (&state.pool, &state.native.apple) else {
        return refusal(StoreError::Unavailable);
    };
    match verifier.notification(&body.signed_payload, Utc::now()) {
        Ok(Some(purchase)) => match store_iap::record(pool, &purchase, None, false, None).await {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(err) => refusal(err),
        },
        Ok(None) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => refusal(err),
    }
}

#[derive(Deserialize)]
pub(super) struct Push {
    message: PushMessage,
}
#[derive(Deserialize)]
struct PushMessage {
    data: String,
}

pub(super) async fn google_rtdn(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(push): Json<Push>,
) -> Response {
    let (Some(pool), Some(verifier)) = (&state.pool, &state.native.play) else {
        return refusal(StoreError::Unavailable);
    };
    let Some(token) = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|v| v.len() <= 4096)
    else {
        return error(StatusCode::UNAUTHORIZED, "push_bearer_required");
    };
    match verifier.authenticate_rtdn(token).await {
        Ok(()) => {}
        Err(StoreError::Invalid) => return error(StatusCode::UNAUTHORIZED, "push_bearer_invalid"),
        Err(err) => return refusal(err),
    }
    let Some(data) = STANDARD
        .decode(push.message.data)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
    else {
        return refusal(StoreError::Invalid);
    };
    if data["packageName"].as_str() != Some(APP_ID) {
        return refusal(StoreError::Invalid);
    }
    // Authenticated Pub/Sub full voids for subscriptions are final. A
    // publisher snapshot may still report active (or no longer have a token).
    if let Some(voided) = data.get("voidedPurchaseNotification") {
        if voided["productType"].as_u64() == Some(1) && voided["refundType"].as_u64() == Some(1) {
            let Some(token) = voided["purchaseToken"]
                .as_str()
                .filter(|t| store_iap::play::valid_token(t))
            else {
                return refusal(StoreError::Invalid);
            };
            return match store_iap::void(pool, verifier.provider(), token).await {
                Ok(()) => StatusCode::NO_CONTENT.into_response(),
                Err(err) => refusal(err),
            };
        }
        return StatusCode::NO_CONTENT.into_response();
    }
    let Some(token) = data
        .pointer("/subscriptionNotification/purchaseToken")
        .and_then(Value::as_str)
    else {
        return StatusCode::NO_CONTENT.into_response();
    };
    match project_google(
        pool,
        verifier,
        None,
        GoogleProof {
            purchase_token: token.to_string(),
        },
    )
    .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => refusal(err),
    }
}
