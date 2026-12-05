//! The play gate through the router with Sylphx Money as the only source of
//! access: a paid user plays a fourth game and the archive, an unpaid user who
//! has used today's three free picks is refused with `plus_required`, and
//! Money outages cannot unlock paid content or block a free pick.
//! Needs `PUZZLED_TEST_DATABASE_URL` (CI sets it).

use std::sync::{Arc, Mutex};

use axum::body::{to_bytes, Body};
use axum::extract::State;
use axum::http::{Method, Request, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::test_support::{fresh_database, token};
use crate::{router, AppState};
use puzzled_capabilities::money::Money;

const PAID: &str = "0b6f7d3e-1111-4a4a-9c9c-0000000000b1";
const UNPAID: &str = "0b6f7d3e-1111-4a4a-9c9c-0000000000b2";
const OUTAGE: &str = "0b6f7d3e-1111-4a4a-9c9c-0000000000b3";

#[path = "practice_rpc_tests.rs"]
mod practice_rpc_tests;

#[derive(Default)]
struct FakeMoney {
    /// Subjects that hold `plus`.
    paid: Vec<String>,
    /// Answer every entitlement check with a 503.
    down: bool,
    /// Answer only the `seats` check with a 503.
    seats_down: bool,
}

type Fake = Arc<Mutex<FakeMoney>>;

async fn check(State(fake): State<Fake>, Json(body): Json<Value>) -> (StatusCode, Json<Value>) {
    let fake = fake.lock().unwrap();
    if fake.down {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({})));
    }
    let subject = body["subject"]["end_user"].as_str().unwrap_or_default();
    if body["feature"] == "seats" {
        if fake.seats_down {
            return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({})));
        }
        return (
            StatusCode::OK,
            Json(json!({"decision": "entitled", "entitled": true, "limit": "4"})),
        );
    }
    let held = fake.paid.iter().any(|p| p == subject);
    let entitled = held && (body["feature"] == "plus" || body["feature"] == "family");
    (
        StatusCode::OK,
        Json(
            json!({"decision": if entitled { "entitled" } else { "not_entitled" }, "entitled": entitled}),
        ),
    )
}

/// One product with `plus` so sales are open.
async fn catalog() -> Json<Value> {
    Json(json!({"spec": {"products": [{
        "key": "solo", "display_name": "Plus",
        "features": {"plus": "true", "seats": "1"},
        "prices": [{"key": "k_m", "recurring_interval": "month", "tax_behavior": "inclusive",
                    "unit_amounts": {"USD": "1100"}}]
    }]}}))
}

async fn spawn_money(fake: Fake) -> Money {
    let app = Router::new()
        .route(
            "/v1/orgs/o/projects/p/envs/e/entitlement_grants:check",
            post(check),
        )
        .route(
            "/v1/orgs/o/projects/p/envs/e/price_catalogs/default",
            get(catalog),
        )
        .with_state(fake);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    Money::new(
        &format!("http://{addr}/v1/orgs/o/projects/p/envs/e"),
        "sk_test",
        "https://puzzled.test",
    )
}

fn archive_day() -> String {
    puzzled_core::puzzle_play::daily_time::product_day_key(chrono::Utc::now())
        .pred_opt()
        .unwrap()
        .to_string()
}

async fn get_daily(app: &Router, body: Value, bearer: &str) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/puzzled.v1.PuzzleService/GetDaily")
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {bearer}"))
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// The game a player asks for after spending today's picks elsewhere.
fn paid_game() -> &'static str {
    "sudoku"
}

/// One of the games [`spend_free_picks`] takes.
fn free_game() -> &'static str {
    "crossword"
}

/// Use all of today's free picks for `user` on games other than [`paid_game`].
async fn spend_free_picks(pool: &sqlx::PgPool, user: &str) {
    let today = puzzled_core::puzzle_play::daily_time::product_day_key(chrono::Utc::now());
    for slug in ["crossword", "word-guess", "word-groups"] {
        sqlx::query(
            "INSERT INTO daily_free_picks (user_id, day_key, game_slug) VALUES ($1::uuid, $2, $3)",
        )
        .bind(user)
        .bind(today)
        .bind(slug)
        .execute(pool)
        .await
        .unwrap();
    }
}

fn refused(body: &Value, code: &str) -> bool {
    body["message"].as_str().unwrap_or("").contains(code)
}

#[tokio::test]
async fn money_alone_decides_who_plays_paid_games_and_the_archive() {
    let _key = crate::capabilities::identity_access::adapters::platform_jwt::test_key_lock()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(pool) = fresh_database().await else {
        return;
    };
    let fake: Fake = Arc::default();
    fake.lock().unwrap().paid.push(PAID.to_string());
    let money = spawn_money(fake.clone()).await;
    let app = router(AppState::new(Some(pool.clone())).with_money(Some(money)));
    let archive = json!({"gameSlug": free_game(), "puzzleDate": archive_day()});

    // Paid: a Plus-only game and the archive both open.
    let paid_token = token(PAID);
    let (status, body) = get_daily(&app, json!({"gameSlug": paid_game()}), &paid_token).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = get_daily(&app, archive.clone(), &paid_token).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Unpaid: any game opens while a pick is left, and a look spends none.
    let unpaid_token = token(UNPAID);
    let (status, body) = get_daily(&app, json!({"gameSlug": paid_game()}), &unpaid_token).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // Picks used: a picked game still plays; a fourth game and the archive are refused.
    spend_free_picks(&pool, UNPAID).await;
    let (status, _) = get_daily(&app, json!({"gameSlug": free_game()}), &unpaid_token).await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = get_daily(&app, json!({"gameSlug": paid_game()}), &unpaid_token).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(refused(&body, "plus_required"), "{body}");
    let (status, body) = get_daily(&app, archive.clone(), &unpaid_token).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(refused(&body, "plus_required_archive"), "{body}");

    // Billing failure is not a grant. Free picks still bypass billing.
    fake.lock().unwrap().down = true;
    let outage_token = token(OUTAGE);
    spend_free_picks(&pool, OUTAGE).await;
    let (status, body) = get_daily(&app, json!({"gameSlug": paid_game()}), &outage_token).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(refused(&body, "plus_required"), "{body}");
    let (status, _) = get_daily(&app, json!({"gameSlug": free_game()}), &outage_token).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn without_money_nothing_is_sold_and_nothing_is_locked() {
    let _key = crate::capabilities::identity_access::adapters::platform_jwt::test_key_lock()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(pool) = fresh_database().await else {
        return;
    };
    let app = router(AppState::new(Some(pool)));
    let (status, body) = get_daily(&app, json!({"gameSlug": paid_game()}), &token(UNPAID)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

async fn call(app: &Router, path: &str, body: Value, bearer: &str) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(path)
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {bearer}"))
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn a_family_join_is_refused_and_retryable_when_money_cannot_answer_seats() {
    let _key = crate::capabilities::identity_access::adapters::platform_jwt::test_key_lock()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(pool) = fresh_database().await else {
        return;
    };
    let fake: Fake = Arc::default();
    // PAID owns a family plan; UNPAID and OUTAGE try to join it.
    fake.lock().unwrap().paid.push(PAID.to_string());
    sqlx::query(r#"INSERT INTO "family_groups" ("owner_user_id", "invite_code") VALUES ($1::uuid, 'FAMILYCODE')"#)
        .bind(PAID)
        .execute(&pool)
        .await
        .unwrap();
    let money = spawn_money(fake.clone()).await;
    let app = router(AppState::new(Some(pool.clone())).with_money(Some(money)));
    let join = json!({"inviteCode": "FAMILYCODE"});

    // Seats unanswered: no new member, and the error is the retryable one.
    fake.lock().unwrap().seats_down = true;
    let (status, body) = call(
        &app,
        "/puzzled.v1.BillingService/JoinFamily",
        join.clone(),
        &token(OUTAGE),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(refused(&body, "seats_unavailable"), "{body}");

    // Seats answered: the same join succeeds, and the member then plays.
    fake.lock().unwrap().seats_down = false;
    let member = token(UNPAID);
    let (status, body) = call(&app, "/puzzled.v1.BillingService/JoinFamily", join, &member).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    spend_free_picks(&pool, UNPAID).await;
    let (status, body) = get_daily(&app, json!({"gameSlug": paid_game()}), &member).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

/// No existing-player exemption: an account with old finished sessions but no
/// Plus is refused a fourth game exactly like a new account.
#[tokio::test]
async fn an_account_with_old_play_history_is_still_locked_without_plus() {
    let _key = crate::capabilities::identity_access::adapters::platform_jwt::test_key_lock()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(pool) = fresh_database().await else {
        return;
    };
    const HISTORY: &str = "0b6f7d3e-1111-4a4a-9c9c-0000000000c1";
    sqlx::query("INSERT INTO auth_subjects (subject, user_id) VALUES ($1, $1::uuid)")
        .bind(HISTORY)
        .execute(&pool)
        .await
        .unwrap();
    let finished = chrono::Utc::now() - chrono::Duration::days(400);
    sqlx::query(
        "INSERT INTO game_sessions (user_id, game_slug, status, started_at, completed_at) \
         VALUES ($1::uuid, 'sudoku', 'won', $2, $2)",
    )
    .bind(HISTORY)
    .bind(finished.naive_utc())
    .execute(&pool)
    .await
    .unwrap();
    spend_free_picks(&pool, HISTORY).await;
    let money = spawn_money(Arc::default()).await;
    let app = router(AppState::new(Some(pool)).with_money(Some(money)));

    let (status, body) = get_daily(&app, json!({"gameSlug": paid_game()}), &token(HISTORY)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(refused(&body, "plus_required"), "{body}");
}

#[tokio::test]
async fn checkout_return_refresh_unlocks_paid_play_only_after_money_confirms() {
    let _key = crate::capabilities::identity_access::adapters::platform_jwt::test_key_lock()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(pool) = fresh_database().await else {
        return;
    };
    let fake: Fake = Arc::default();
    spend_free_picks(&pool, UNPAID).await;
    let money = spawn_money(fake.clone()).await;
    let app = router(AppState::new(Some(pool)).with_money(Some(money)));
    let bearer = token(UNPAID);
    let (status, _) = get_daily(&app, json!({"gameSlug": paid_game()}), &bearer).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // A return URL/refresh request is not a grant.
    async fn refresh(app: &Router, bearer: &str) -> Value {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/puzzled.v1.BillingService/GetSubscription")
                    .header("content-type", "application/json")
                    .header("authorization", format!("Bearer {bearer}"))
                    .body(Body::from(r#"{"refresh":true}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }
    assert_ne!(refresh(&app, &bearer).await["entitled"], true);
    fake.lock().unwrap().paid.push(UNPAID.into());
    let (status, _) = get_daily(&app, json!({"gameSlug": paid_game()}), &bearer).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "paid play follows Money without a refresh"
    );
    assert_eq!(refresh(&app, &bearer).await["entitled"], true);
    let (status, body) = get_daily(&app, json!({"gameSlug": paid_game()}), &bearer).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = get_daily(
        &app,
        json!({"gameSlug": free_game(), "puzzleDate": archive_day()}),
        &bearer,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn regional_catalog_projects_all_prices_and_routes_guest_checkout_to_the_quoted_key() {
    #[derive(Default)]
    struct FakeCatalog {
        catalog: Value,
        sessions: Vec<Value>,
    }
    type StateRef = Arc<Mutex<FakeCatalog>>;

    let wire: Value =
        serde_json::from_str(include_str!("../tests/fixtures/tryit-money-catalog.json")).unwrap();
    assert_eq!(
        wire["spec"]["products"]
            .as_array()
            .unwrap()
            .iter()
            .map(|product| product["prices"].as_array().unwrap().len())
            .sum::<usize>(),
        10
    );
    let fake: StateRef = Arc::new(Mutex::new(FakeCatalog {
        catalog: wire,
        sessions: Vec::new(),
    }));
    let fake_app = Router::new()
        .route(
            "/v1/orgs/o/projects/p/envs/e/price_catalogs/default",
            get(|State(state): State<StateRef>| async move {
                Json(state.lock().unwrap().catalog.clone())
            }),
        )
        .route(
            "/v1/orgs/o/projects/p/envs/e/checkout_sessions",
            post(
                |State(state): State<StateRef>, Json(body): Json<Value>| async move {
                    state.lock().unwrap().sessions.push(body);
                    (
                        StatusCode::OK,
                        Json(json!({
                            "name": "orgs/o/projects/p/envs/e/checkout_sessions/chk_1",
                            "url": "https://checkout.example/pay/cs_1",
                            "state": "open",
                        })),
                    )
                },
            ),
        )
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, fake_app).await.unwrap() });
    let money = Money::new(
        &format!("http://{addr}/v1/orgs/o/projects/p/envs/e"),
        "sk_test",
        "https://puzzled.test",
    );

    // Checkout needs a configured pool, but this fixture omits the optional
    // processor session ID, so no alias is stored and it never opens a DB connection.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgresql://localhost/unused_fixture")
        .unwrap();
    let app = router(AppState::new(Some(pool)).with_money(Some(money)));
    let request = |rpc: &str, body: Value| {
        Request::post(format!("/puzzled.v1.BillingService/{rpc}"))
            .header("content-type", "application/json")
            .header("connect-protocol-version", "1")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let res = app
        .clone()
        .oneshot(request("ListPlans", json!({})))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res: Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 65_536).await.unwrap()).unwrap();
    assert_eq!(res["salesOpen"], true);
    assert_eq!(res["familyMaxMembers"], 4);
    let plans = res["plans"].as_array().unwrap();
    assert_eq!(plans.len(), 5);
    for (id, lookup_key, usd, cad, eur, gbp, hkd) in [
        (
            "individual_once",
            "puzzled_starter_unlock",
            300,
            500,
            300,
            300,
            2800,
        ),
        (
            "individual_monthly",
            "plus_individual_monthly",
            500,
            800,
            500,
            500,
            3800,
        ),
        (
            "individual_yearly",
            "plus_individual_yearly",
            5000,
            8000,
            5000,
            5000,
            38000,
        ),
        (
            "family_monthly",
            "plus_family_monthly",
            900,
            1200,
            900,
            900,
            6800,
        ),
        (
            "family_yearly",
            "plus_family_yearly",
            9000,
            12000,
            9000,
            9000,
            68000,
        ),
    ] {
        let plan = plans.iter().find(|plan| plan["id"] == id).unwrap();
        if id == "individual_once" {
            assert_eq!(plan["accessDays"], 3);
        }
        let prices = plan["prices"].as_array().unwrap();
        assert_eq!(
            prices
                .iter()
                .map(|price| price["currency"].as_str().unwrap())
                .collect::<Vec<_>>(),
            [
                "aud", "cad", "eur", "gbp", "hkd", "idr", "jpy", "krw", "myr", "nzd", "php", "sgd",
                "thb", "twd", "usd", "vnd"
            ]
        );
        for price in prices {
            let tax = if price["currency"] == "usd" || price["currency"] == "cad" {
                "exclusive"
            } else {
                "inclusive"
            };
            assert_eq!(price["taxBehavior"], tax, "{id} {price}");
        }
        let item = |currency, amount| {
            let price = prices
                .iter()
                .find(|price| price["currency"] == currency)
                .unwrap();
            assert_eq!(price["unitAmountMinor"], amount, "{id} {currency}");
        };
        for (currency, minor) in [
            ("usd", usd),
            ("cad", cad),
            ("eur", eur),
            ("gbp", gbp),
            ("hkd", hkd),
        ] {
            item(currency, minor.to_string());
            let expected = if matches!(currency, "usd" | "cad") {
                format!("{lookup_key}_exclusive")
            } else {
                lookup_key.to_string()
            };
            let res = app
                .clone()
                .oneshot(request(
                    "CreateCheckout",
                    json!({
                        "planId": id, "locale": "en-US", "currency": currency,
                        "immediateSupplyConsent": id == "individual_once",
                    }),
                ))
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK, "{id} {currency}");
            let body = fake.lock().unwrap().sessions.pop().unwrap();
            assert_eq!(body["line_items"][0]["price"], expected);
            assert_eq!(body["currency_code"], currency.to_ascii_uppercase());
        }
    }
    let res = app
        .oneshot(request(
            "CreateCheckout",
            json!({
                "planId": "individual_yearly", "locale": "en-US", "currency": "xyz",
            }),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert!(fake.lock().unwrap().sessions.is_empty());
}
