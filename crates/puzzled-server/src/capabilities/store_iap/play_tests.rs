#![allow(clippy::unwrap_used)]

use super::*;
use crate::test_support::fresh_database;

struct Fixture(Value);
impl Publisher for Fixture {
    async fn subscription(&self, _: &str) -> Result<Subscription> {
        serde_json::from_value(self.0.clone()).map_err(|_| StoreError::Invalid)
    }
    async fn acknowledge(&self, _: &str, _: &str) -> Result<()> {
        Ok(())
    }
}

fn prepaid(player: Uuid, now: DateTime<Utc>) -> Value {
    json!({"subscriptionState":"SUBSCRIPTION_STATE_ACTIVE", "acknowledgementState":"ACKNOWLEDGEMENT_STATE_PENDING", "startTime": now,
        "externalAccountIdentifiers": {"obfuscatedExternalAccountId": player}, "lineItems": [
          {"productId":"tryit_3day_pass", "expiryTime": now + chrono::TimeDelta::hours(72), "prepaidPlan":{}, "offerDetails":{"basePlanId":"pass-3d"}}]})
}

#[tokio::test]
async fn publisher_binding_state_and_prepaid_plan_are_authoritative() {
    let now = Utc::now();
    let player = Uuid::now_v7();
    let mut source = Fixture(prepaid(player, now));
    let verified = verify(&source, "receipt-1", now, false).await.unwrap();
    assert!(verified.ack && !verified.purchase.revoked);
    assert_eq!(verified.purchase.account, Some(player));
    assert_eq!(
        (verified.purchase.expires - verified.purchase.starts).num_hours(),
        72
    );
    assert!(verify(&source, "../another", now, false).await.is_err());
    source.0["lineItems"][0]["offerDetails"]["basePlanId"] = json!("monthly");
    assert!(verify(&source, "receipt-1", now, false).await.is_err());
    source.0 = prepaid(player, now);
    source.0["testPurchase"] = json!({});
    assert!(verify(&source, "receipt-1", now, false).await.is_err());
    source.0["subscriptionState"] = json!("SUBSCRIPTION_STATE_ON_HOLD");
    assert!(
        verify(&source, "receipt-1", now, true)
            .await
            .unwrap()
            .purchase
            .revoked
    );
}

#[tokio::test]
async fn replay_expiry_revocation_and_erasure_cannot_reassign_a_store_grant() {
    let Some(pool) = fresh_database().await else {
        return;
    };
    let now = Utc::now();
    let (player, other) = (Uuid::now_v7(), Uuid::now_v7());
    for id in [player, other] {
        sqlx::query("INSERT INTO auth_subjects (user_id, subject) VALUES ($1,$2)")
            .bind(id)
            .bind(format!("principal-{id}"))
            .execute(&pool)
            .await
            .unwrap();
    }
    let receipt = verify(&Fixture(prepaid(player, now)), "receipt-1", now, false)
        .await
        .unwrap()
        .purchase;
    for _ in 0..2 {
        super::super::record(&pool, &receipt, Some(player), false, None)
            .await
            .unwrap();
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM store_purchases")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    assert_eq!(
        super::super::record(&pool, &receipt, Some(other), false, None).await,
        Err(StoreError::Conflict)
    );
    assert!(super::super::active(&pool, &player.to_string(), false, now)
        .await
        .unwrap());
    assert!(
        puzzled_capabilities::billing::service::access(&pool, None, &player.to_string())
            .await
            .unwrap()
            .entitled
    );
    assert!(!super::super::active(&pool, &player.to_string(), true, now)
        .await
        .unwrap());
    assert!(
        !super::super::active(&pool, &player.to_string(), false, receipt.expires)
            .await
            .unwrap()
    );
    let mut source = prepaid(player, now);
    source["subscriptionState"] = json!("SUBSCRIPTION_STATE_EXPIRED");
    let refund = verify(
        &Fixture(source),
        "receipt-1",
        now + chrono::TimeDelta::seconds(1),
        false,
    )
    .await
    .unwrap()
    .purchase;
    super::super::record(&pool, &refund, None, false, None)
        .await
        .unwrap();
    super::super::record(&pool, &receipt, Some(player), false, None)
        .await
        .unwrap();
    assert!(
        !super::super::active(&pool, &player.to_string(), false, now)
            .await
            .unwrap()
    );
    crate::capabilities::preferences::adapters::account_deletion::erase_player(
        &pool, player, None, None,
    )
    .await
    .unwrap();
    let detached: bool =
        sqlx::query_scalar("SELECT detached AND user_id IS NULL FROM store_purchases")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(detached);
}

#[tokio::test]
async fn full_void_cannot_be_undone_by_an_active_snapshot_or_replay() {
    let Some(pool) = fresh_database().await else {
        return;
    };
    let now = Utc::now();
    let player = Uuid::now_v7();
    sqlx::query("INSERT INTO auth_subjects (user_id, subject) VALUES ($1,$2)")
        .bind(player)
        .bind(format!("principal-{player}"))
        .execute(&pool)
        .await
        .unwrap();
    let user = player.to_string();
    for (token, void_first) in [("void-first", true), ("purchase-first", false)] {
        let source = Fixture(prepaid(player, now));
        if !void_first {
            let snapshot = verify(&source, token, now, false).await.unwrap().purchase;
            super::super::record(&pool, &snapshot, Some(player), false, None)
                .await
                .unwrap();
            assert!(super::super::active(&pool, &user, false, now)
                .await
                .unwrap());
        }
        for _ in 0..2 {
            super::super::void(&pool, "google", token).await.unwrap();
        }
        let later = now + chrono::TimeDelta::seconds(1);
        let snapshot = verify(&source, token, later, false).await.unwrap().purchase;
        super::super::record(&pool, &snapshot, Some(player), false, None)
            .await
            .unwrap();
        assert!(!super::super::active(&pool, &user, false, later)
            .await
            .unwrap());
    }
}
