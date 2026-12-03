use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use super::{Ownership, Purchase, Result, StoreError};
use crate::capabilities::identity_access::adapters::guest_credentials::lock_players;

fn fingerprint(receipt: &str) -> String {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    URL_SAFE_NO_PAD.encode(Sha256::digest(receipt.as_bytes()))
}

fn unavailable(err: sqlx::Error) -> StoreError {
    tracing::warn!(
        sqlstate = err.as_database_error().and_then(|e| e.code()).as_deref(),
        "store purchase projection failed"
    );
    StoreError::Unavailable
}

/// The verified purchase must target the signed-in player. Callbacks can
/// update an existing row or attach to a current mapped account if the store
/// attests the account id. An erased purchase can never attach again.
pub(crate) async fn record(
    pool: &PgPool,
    purchase: &Purchase,
    caller: Option<Uuid>,
    family_proven: bool,
    replaces: Option<&str>,
) -> Result<()> {
    let proposed = match (caller, purchase.account, purchase.ownership) {
        (Some(caller), Some(owner), Ownership::Purchased) if owner == caller => Some(caller),
        (Some(caller), _, Ownership::FamilyShared) if family_proven => Some(caller),
        (Some(_), _, _) => return Err(StoreError::Conflict),
        (None, owner, _) => owner,
    };
    let mut tx = pool.begin().await.map_err(unavailable)?;
    let family_key = if purchase.ownership == Ownership::FamilyShared {
        purchase.family_app_transaction.as_deref().map(fingerprint)
    } else {
        None
    };
    if let Some(key) = &family_key {
        // A recipient keeps the same download id across renewals and devices.
        // Serialize the entire family line, not just one renewal transaction.
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('tryit-family:' || $1 || ':' || $2, 0))",
        )
        .bind(purchase.provider)
        .bind(key)
        .execute(&mut *tx)
        .await
        .map_err(unavailable)?;
    }
    let existing: Option<(Option<Uuid>, bool)> = if let Some(key) = &family_key {
        sqlx::query_as("SELECT user_id, detached FROM store_purchases WHERE provider=$1 AND family_key=$2 AND (user_id IS NOT NULL OR detached) LIMIT 1")
            .bind(purchase.provider).bind(key).fetch_optional(&mut *tx).await.map_err(unavailable)?
    } else {
        None
    };
    if existing.is_some_and(|(bound, detached)| caller.is_some() && (detached || bound != proposed))
    {
        return Err(StoreError::Conflict);
    }
    let proposed = proposed.or_else(|| existing.and_then(|(bound, _)| bound));
    let owner = if let Some(player) = proposed {
        lock_players(&mut tx, vec![player])
            .await
            .map_err(unavailable)?;
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM auth_subjects WHERE user_id = $1)")
                .bind(player)
                .fetch_one(&mut *tx)
                .await
                .map_err(unavailable)?;
        if !exists && caller.is_some() {
            return Err(StoreError::Conflict);
        }
        exists.then_some(player)
    } else {
        None
    };
    let family_detached =
        existing.is_some_and(|(_, detached)| detached) || (proposed.is_some() && owner.is_none());
    let receipt = fingerprint(&purchase.receipt_key);
    // Serializes identical receipt claims including a notification that arrives
    // before restore. New observations cannot clobber another account binding.
    let (actual, detached, sku, ownership): (Option<Uuid>, bool, String, String) = sqlx::query_as(
        "INSERT INTO store_purchases (provider, receipt_hash, user_id, sku, ownership, starts_at, expires_at, observed_at, revoked, family_key, detached) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) ON CONFLICT (provider, receipt_hash) DO UPDATE SET \
           user_id = CASE WHEN NOT store_purchases.detached AND NOT EXCLUDED.detached THEN COALESCE(store_purchases.user_id, EXCLUDED.user_id) ELSE NULL END, \
           detached = store_purchases.detached OR EXCLUDED.detached, \
           starts_at = CASE WHEN EXCLUDED.observed_at > store_purchases.observed_at THEN EXCLUDED.starts_at ELSE store_purchases.starts_at END, \
           expires_at = CASE WHEN EXCLUDED.observed_at > store_purchases.observed_at THEN EXCLUDED.expires_at ELSE store_purchases.expires_at END, \
           revoked = CASE WHEN EXCLUDED.observed_at > store_purchases.observed_at THEN EXCLUDED.revoked \
                     WHEN EXCLUDED.observed_at = store_purchases.observed_at THEN store_purchases.revoked OR EXCLUDED.revoked ELSE store_purchases.revoked END, \
           observed_at = GREATEST(store_purchases.observed_at, EXCLUDED.observed_at) \
         RETURNING user_id, detached, sku, ownership")
        .bind(purchase.provider).bind(&receipt).bind(owner).bind(purchase.sku.code()).bind(purchase.ownership.code())
        .bind(purchase.starts).bind(purchase.expires).bind(purchase.observed).bind(purchase.revoked).bind(family_key).bind(family_detached)
        .fetch_one(&mut *tx).await.map_err(unavailable)?;
    if caller.is_some_and(|c| Some(c) != actual || detached)
        || owner.zip(actual).is_some_and(|(a, b)| a != b)
        || sku != purchase.sku.code()
        || ownership != purchase.ownership.code()
    {
        return Err(StoreError::Conflict);
    }
    // When Play replaces a token, the earlier one cannot continue granting
    // independently. Leave it usable until a future prepaid top-up begins.
    if let Some(old) = replaces.filter(|_| !purchase.revoked && actual.is_some()) {
        sqlx::query("UPDATE store_purchases SET expires_at = LEAST(expires_at, $4) WHERE provider = $1 AND receipt_hash = $2 AND user_id = $3")
            .bind(purchase.provider).bind(fingerprint(old)).bind(actual).bind(purchase.starts).execute(&mut *tx).await.map_err(unavailable)?;
    }
    tx.commit().await.map_err(unavailable)
}

// A verified full void is terminal even if the purchase snapshot has not caught up.
// This also handles a void arriving before a purchase is first projected.
pub(crate) async fn void(pool: &PgPool, provider: &str, token: &str) -> Result<()> {
    sqlx::query("INSERT INTO store_voids (provider, receipt_hash) VALUES ($1, $2) ON CONFLICT (provider, receipt_hash) DO UPDATE SET receipt_hash = EXCLUDED.receipt_hash")
        .bind(provider).bind(fingerprint(token)).execute(pool).await.map_err(unavailable)?;
    Ok(())
}

pub(crate) async fn active(
    pool: &PgPool,
    user_id: &str,
    family_owner: bool,
    now: DateTime<Utc>,
) -> std::result::Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM store_purchases WHERE user_id = $1::uuid AND NOT revoked AND NOT detached AND NOT EXISTS (SELECT 1 FROM store_voids v WHERE v.provider = store_purchases.provider AND v.receipt_hash = store_purchases.receipt_hash) AND starts_at <= $2 AND expires_at > $2 AND (NOT $3 OR (ownership = 'PURCHASED' AND sku IN ('tryit_family_monthly','tryit_family_annual'))))")
        .bind(user_id).bind(now).bind(family_owner).fetch_one(pool).await
}
