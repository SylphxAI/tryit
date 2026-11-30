use serde_json::{json, Value};

use super::super::client::Subscription;
use super::super::Money;
use super::{fake_money, USER};

fn sub(user: &str, status: &str, ends: bool) -> Value {
    json!({"name": "orgs/o/projects/p/envs/e/customer_subscriptions/csb_1",
           "subject": {"end_user": user}, "status": status, "cancel_at_period_end": ends,
           "current_period_end_time": "2099-01-01T00:00:00Z",
           "items": [{"price": "k_solo_m", "quantity": 1}]})
}

#[tokio::test]
async fn erasure_guard_sees_a_renewing_money_subscription() {
    let (money, _) = fake_money(
        200,
        json!({"customer_subscriptions": [sub(USER, "active", false)]}),
    )
    .await;
    assert_eq!(money.has_renewing_subscription(USER).await, Ok(true));
}

#[tokio::test]
async fn erasure_guard_ignores_ended_cancelled_and_other_peoples_subscriptions() {
    let rows = json!({"customer_subscriptions": [
        sub(USER, "active", true),
        sub(USER, "canceled", false),
        sub("someone-else", "active", false)]});
    let (money, _) = fake_money(200, rows).await;
    assert_eq!(money.has_renewing_subscription(USER).await, Ok(false));
    let (money, _) = fake_money(200, json!({})).await;
    assert_eq!(money.has_renewing_subscription(USER).await, Ok(false));
}

#[tokio::test]
async fn erasure_guard_fails_closed_on_every_status_not_known_to_be_over() {
    for status in [
        "past_due",
        "incomplete",
        "unpaid",
        "paused",
        "some_future_status",
        "",
    ] {
        let (money, _) = fake_money(
            200,
            json!({"customer_subscriptions": [sub(USER, status, false)]}),
        )
        .await;
        assert_eq!(
            money.has_renewing_subscription(USER).await,
            Ok(true),
            "status {status:?}"
        );
    }
    for status in ["canceled", "incomplete_expired", "expired"] {
        let (money, _) = fake_money(
            200,
            json!({"customer_subscriptions": [sub(USER, status, false)]}),
        )
        .await;
        assert_eq!(
            money.has_renewing_subscription(USER).await,
            Ok(false),
            "status {status:?}"
        );
    }
    let (money, _) = fake_money(
        200,
        json!({"customer_subscriptions": [sub(USER, "some_future_status", true)]}),
    )
    .await;
    assert_eq!(money.has_renewing_subscription(USER).await, Ok(false));
}

#[test]
fn entitlement_live_is_unchanged_by_the_erasure_rule() {
    let s = Subscription {
        id: "x".into(),
        status: "some_future_status".into(),
        cancel_at_period_end: false,
        current_period_end: None,
        trial_end: None,
        currency_code: "usd".into(),
        price_keys: vec![],
        source: "stripe".into(),
        scheduled_plan_change: None,
        has_pending_plan_change: false,
    };
    assert!(!s.live() && !s.renews() && s.renews_for_erasure());
}

#[tokio::test]
async fn erasure_guard_errors_when_money_is_unavailable() {
    let (money, _) = fake_money(503, json!({})).await;
    assert!(money.has_renewing_subscription(USER).await.is_err());
    let gone = Money::new("http://127.0.0.1:1/env", "sk_test", "https://puzzled.test");
    assert!(gone.has_renewing_subscription(USER).await.is_err());
}

#[tokio::test]
async fn subscriptions_are_read_with_their_period_and_prices() {
    let (money, _) = fake_money(
        200,
        json!({"customer_subscriptions": [sub(USER, "active", false)]}),
    )
    .await;
    let subs = money.subscriptions(USER).await.unwrap();
    assert_eq!(subs.len(), 1);
    assert_eq!(subs[0].id, "csb_1");
    assert!(subs[0].live() && subs[0].renews());
    assert_eq!(subs[0].price_keys, ["k_solo_m"]);
    assert_eq!(
        subs[0].current_period_end.unwrap().timestamp(),
        4_070_908_800_i64
    );
}

#[tokio::test]
async fn a_trialing_subscription_is_read_with_its_trial_end() {
    let mut row = sub(USER, "trialing", false);
    row["trial_end_time"] = json!("2098-12-29T00:00:00Z");
    let (money, _) = fake_money(200, json!({"customer_subscriptions": [row]})).await;
    let subs = money.subscriptions(USER).await.unwrap();
    assert_eq!(subs[0].trial_end.unwrap().timestamp(), 4_070_649_600_i64);
    assert_eq!(
        subs[0].current_period_end.unwrap().timestamp(),
        4_070_908_800_i64
    );
    // No trial: none is invented from the period end.
    let (money, _) = fake_money(
        200,
        json!({"customer_subscriptions": [sub(USER, "active", false)]}),
    )
    .await;
    assert_eq!(money.subscriptions(USER).await.unwrap()[0].trial_end, None);
}

#[tokio::test]
async fn cancel_ends_at_the_period_end_with_no_refund_and_resume_undoes_it() {
    let (money, fake) = fake_money(200, json!({})).await;
    money.cancel_at_period_end("csb_1").await.unwrap();
    money.resume("csb_1").await.unwrap();
    let actions = fake.lock().unwrap().actions.clone();
    assert_eq!(actions[0], r#"csb_1:cancel {"at_period_end":true}"#);
    assert!(!actions[0].contains("refund"));
    assert_eq!(actions[1], "csb_1:resume {}");
    // An id cannot escape its path segment.
    money.cancel_at_period_end("../x").await.unwrap();
    assert!(fake.lock().unwrap().actions[2].starts_with("x:cancel"));
}

#[tokio::test]
async fn portal_session_url_comes_from_money() {
    let (money, fake) = fake_money(200, json!({})).await;
    let url = money
        .portal_url(USER, "https://puzzled.test/settings/subscription")
        .await
        .unwrap();
    assert_eq!(url, "https://portal.example/p/1");
    assert!(fake.lock().unwrap().actions[0].contains(USER));
    let (down, _) = fake_money(503, json!({})).await;
    assert!(down.portal_url(USER, "https://x").await.is_err());
}

#[tokio::test]
async fn a_subscription_row_with_omitted_fields_is_read_not_dropped() {
    let row = json!({"name": "orgs/o/projects/p/envs/e/customer_subscriptions/csb_1",
                     "subject": {"end_user": USER}});
    let (money, _) = fake_money(200, json!({"customer_subscriptions": [row]})).await;
    let subs = money.subscriptions(USER).await.unwrap();
    assert_eq!(subs.len(), 1);
    assert!(!subs[0].cancel_at_period_end, "an omitted false is false");
    assert!(!subs[0].live());
    assert_eq!(money.has_renewing_subscription(USER).await, Ok(true));
}

#[tokio::test]
async fn plan_lifecycle_uses_published_money_actions_without_checkout() {
    use axum::{extract::Request, http::StatusCode, response::IntoResponse, Router};
    use std::sync::{Arc, Mutex};

    let captured = Arc::new(Mutex::new(Vec::new()));
    let seen = captured.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = Router::new().fallback(move |req: Request| {
        let seen = seen.clone();
        async move {
            let (parts, body) = req.into_parts();
            let body = axum::body::to_bytes(body, 4096).await.unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let path = parts.uri.path().to_string();
            let key = parts.headers.get("idempotency-key").map(|v| v.to_str().unwrap().to_owned());
            let immediate = body["effective"] == "immediate";
            seen.lock().unwrap().push((path.clone(), key, body));
            let detail_path = "/v1/orgs/o/projects/p/envs/e/customer_subscriptions/csb_1";
            let owner = &detail_path[4..];
            let pending = json!({"name": owner, "subject":{"end_user":USER}, "items":[{"price":"old"}], "pending_plan_change":{
                "product":"family", "price":"next", "payment_state":"action_required", "recovery_url":"https://invoice.stripe.com/i/synthetic"}});
            let answer = if path.ends_with(":previewPlanChange") {
                if immediate {
                    json!({"currency_code":"USD", "amount_due_now_minor":"420", "quote_token":"opaque-fixture"})
                } else {
                    json!({"currency_code":"USD", "charge_minor":"1499", "effective_time":"2099-01-01T00:00:00Z"})
                }
            } else if path.ends_with(":changePlan") {
                if immediate { pending } else {
                    json!({"name":owner, "subject":{"end_user":USER}, "items":[{"price":"old"}], "scheduled_plan_change":{"product":"family", "price":"next"}})
                }
            } else if path == detail_path {
                pending
            } else if path.ends_with(":cancelScheduledPlanChange") {
                json!({"items":[{"price":"old"}]})
            } else {
                return StatusCode::NOT_FOUND.into_response();
            };
            axum::Json(answer).into_response()
        }
    });
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let money = Money::new(
        &format!("http://{addr}/v1/orgs/o/projects/p/envs/e"),
        "sk_fixture",
        "https://puzzled.test",
    );
    let quote = money
        .quote_plan_change(
            "csb_1",
            "family",
            "next",
            sylphx::money::PlanChangeEffective::PeriodEnd,
        )
        .await
        .unwrap();
    assert_eq!(quote.charge_minor, 1499);
    for _ in 0..2 {
        let scheduled = money
            .change_plan("csb_1", USER, "family", "next", "schedule-once", None)
            .await
            .unwrap();
        assert_eq!(scheduled.items[0].price, "old");
        assert_eq!(scheduled.scheduled_plan_change.unwrap().price, "next");
    }
    let undone = money.undo_plan_change("csb_1", "undo-once").await.unwrap();
    assert_eq!(undone.items[0].price, "old");
    assert!(undone.scheduled_plan_change.is_none());
    let immediate = money
        .quote_plan_change(
            "csb_1",
            "family",
            "next",
            sylphx::money::PlanChangeEffective::Immediate,
        )
        .await
        .unwrap();
    assert_eq!(immediate.amount_due_now_minor, 420);
    let awaiting = money
        .change_plan(
            "csb_1",
            USER,
            "family",
            "next",
            "immediate-once",
            Some(&immediate.quote_token),
        )
        .await
        .unwrap();
    assert_eq!(awaiting.items[0].price, "old");
    assert!(awaiting.pending_plan_change.is_some());
    let detail = money.subscription_detail("csb_1", USER).await.unwrap();
    assert_eq!(
        detail.pending_plan_change.unwrap().recovery_url,
        "https://invoice.stripe.com/i/synthetic"
    );
    assert!(money
        .subscription_detail("csb_1", "somebody_else")
        .await
        .is_err());
    let calls = captured.lock().unwrap();
    assert_eq!(calls.len(), 8);
    assert_eq!(calls[0].2["effective"], "period_end");
    assert_eq!(calls[1], calls[2]);
    assert_eq!(calls[1].1.as_deref(), Some("schedule-once"));
    assert_eq!(
        calls[1].2,
        json!({"product":"family", "price":"next", "effective":"period_end"})
    );
    assert_eq!(calls[3].1.as_deref(), Some("undo-once"));
    assert_eq!(
        calls[4].2,
        json!({"product":"family", "price":"next", "effective":"immediate", "proration_behavior":"always_invoice"})
    );
    assert_eq!(calls[5].1.as_deref(), Some("immediate-once"));
    assert_eq!(
        calls[5].2,
        json!({"product":"family", "price":"next", "effective":"immediate", "proration_behavior":"always_invoice", "payment_behavior":"pending_if_incomplete", "quote_token":"opaque-fixture"})
    );
}
