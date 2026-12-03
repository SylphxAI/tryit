use std::time::Duration;

use serde_json::json;

use super::super::access::{family_active, is_premium, seats, FEATURE_PLUS, FEATURE_SEATS};
use super::super::Money;
use super::{fake_money, granted, USER};

#[tokio::test]
async fn granted_check_makes_the_account_premium() {
    let (money, fake) = fake_money(200, granted()).await;
    assert!(is_premium(&money, USER).await);
    let sent = fake.lock().unwrap().checks[0].clone();
    assert_eq!(sent["subject"]["end_user"], USER);
    assert_eq!(sent["feature"], FEATURE_PLUS);
}

#[tokio::test]
async fn denied_check_is_not_premium() {
    let (money, _) = fake_money(200, json!({"decision": "not_entitled", "entitled": false})).await;
    assert!(!is_premium(&money, USER).await);
    assert!(!family_active(&money, USER).await);
}

#[tokio::test]
async fn money_unavailable_fails_closed() {
    let (money, _) = fake_money(503, json!({"title": "down"})).await;
    assert!(!is_premium(&money, USER).await);
    let (money, _) = fake_money(200, json!("not an object")).await;
    assert!(!is_premium(&money, USER).await);
    // Nothing listens here at all.
    let gone = Money::new("http://127.0.0.1:1/env", "sk_test", "https://puzzled.test");
    assert!(!is_premium(&gone, USER).await);
}

#[tokio::test]
async fn each_access_uses_moneys_current_decision() {
    let (money, fake) = fake_money(200, granted()).await;
    assert!(is_premium(&money, USER).await);
    {
        let mut f = fake.lock().unwrap();
        f.status = 503;
    }
    assert!(!is_premium(&money, USER).await);
    {
        let mut f = fake.lock().unwrap();
        f.status = 200;
        f.answer = json!({"entitled": false});
    }
    assert!(!is_premium(&money, USER).await);
    fake.lock().unwrap().answer = granted();
    assert!(is_premium(&money, USER).await);
    assert_eq!(fake.lock().unwrap().checks.len(), 4);
}

#[tokio::test]
async fn entitlement_never_runs_past_expire_time() {
    let ends = chrono::Utc::now() + chrono::Duration::milliseconds(1200);
    let (money, fake) = fake_money(
        200,
        json!({"decision": "entitled", "entitled": true, "expire_time": ends.to_rfc3339()}),
    )
    .await;
    assert!(is_premium(&money, USER).await);
    tokio::time::sleep(Duration::from_millis(1400)).await;
    // An elapsed end overrides even an affirmative answer from Money.
    assert!(!is_premium(&money, USER).await);
    assert_eq!(fake.lock().unwrap().checks.len(), 2);
}

#[tokio::test]
async fn an_answer_already_past_its_end_grants_nothing() {
    let past = chrono::Utc::now() - chrono::Duration::seconds(5);
    let (money, _) = fake_money(
        200,
        json!({"decision": "entitled", "entitled": true, "expire_time": past.to_rfc3339()}),
    )
    .await;
    assert!(!is_premium(&money, USER).await);
}

#[tokio::test]
async fn seats_is_a_limit_feature() {
    let (money, fake) = fake_money(
        200,
        json!({"decision": "entitled", "entitled": true, "limit": "4"}),
    )
    .await;
    assert_eq!(seats(&money, USER).await, Ok(Some(4)));
    assert_eq!(fake.lock().unwrap().checks[0]["feature"], FEATURE_SEATS);
    let (money, _) = fake_money(200, json!({"decision": "not_entitled", "entitled": false})).await;
    assert_eq!(seats(&money, USER).await, Ok(None));
    // Money unable to answer is an error, not "no seats".
    let (down, _) = fake_money(503, json!({})).await;
    assert!(seats(&down, USER).await.is_err());
}

#[tokio::test]
async fn access_is_money_alone_and_fails_closed() {
    let Some(pool) = crate::test_support::fresh_database().await else {
        return;
    };
    let (granted, _) = fake_money(200, json!({"decision": "entitled", "entitled": true})).await;
    let e = crate::capabilities::billing::service::access(&pool, Some(&granted), USER)
        .await
        .unwrap();
    assert!(e.entitled && e.family_owner.is_none());
    let (down, _) = fake_money(503, json!({})).await;
    let e = crate::capabilities::billing::service::access(&pool, Some(&down), USER)
        .await
        .unwrap();
    assert!(!e.entitled);
    let none = crate::capabilities::billing::service::access(&pool, None, USER)
        .await
        .unwrap();
    assert!(!none.entitled);
}

#[tokio::test]
async fn an_empty_check_answer_is_unavailable_not_an_authoritative_denial() {
    let (money, _) = fake_money(200, json!({})).await;
    assert!(money.try_check(USER, "plus").await.is_err());
    assert!(super::super::access::seats(&money, USER).await.is_err());
    let (money, _) = fake_money(200, json!({"decision": "not_entitled"})).await;
    assert!(!money.try_check(USER, "plus").await.unwrap().entitled);
    assert_eq!(super::super::access::seats(&money, USER).await, Ok(None));
}
