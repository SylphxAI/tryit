#![allow(clippy::unwrap_used)]

use axum::{
    body::Body,
    http::{Method, Request},
    routing::{get, post},
};
use chrono::Utc;
use puzzled_core::puzzle_play::daily_time::product_day_key;
use serde_json::Value;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tower::ServiceExt;

use super::*;
use crate::capabilities::identity_access::adapters::auth_erasure::AuthErasure;
use crate::test_support::{body_json, fresh_database};

const SESSION: &str = "identity_org_session_native_fixture";
const ORG: &str = "organization-0192a000-0000-7000-8000-000000000001";

async fn call(
    app: &Router,
    path: &str,
    method: Method,
    guest: Option<&str>,
    bearer: bool,
    body: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json");
    if let Some(guest) = guest {
        request = request.header(GUEST_HEADER, guest);
    }
    if bearer {
        request = request.header(AUTHORIZATION, format!("Bearer {SESSION}"));
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    (response.status(), body_json(response).await)
}

async fn auth_fixture(player: uuid::Uuid) -> (String, Arc<AtomicBool>) {
    let revoked = Arc::new(AtomicBool::new(false));
    let introspection = Arc::clone(&revoked);
    let erasure = Arc::clone(&revoked);
    let app = Router::new().route("/v1/sessions/current", get(move |headers: HeaderMap| {
        let revoked = Arc::clone(&introspection);
        async move {
            if revoked.load(Ordering::SeqCst) || headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok()) != Some(&format!("Bearer {SESSION}")) {
                return StatusCode::UNAUTHORIZED.into_response();
            }
            Json(json!({"session":{"principal":{"principal_id":format!("principal-{player}"),"state":"active","project_id":ORG}}})).into_response()
        }
    })).route("/v1/privacy-requests", post(move |Json(body): Json<Value>| {
        let revoked = Arc::clone(&erasure);
        async move {
            assert_eq!(body["principal_id"], format!("principal-{player}"));
            assert_eq!(body["request_type"], "delete");
            revoked.store(true, Ordering::SeqCst);
            Json(json!({"privacy_request":{"request_id":"fixture-erasure"}}))
        }
    }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, revoked)
}

#[tokio::test]
async fn cookie_free_play_new_launch_adoption_replay_and_account_erasure() {
    let Some(pool) = fresh_database().await else {
        return;
    };
    let player = uuid::Uuid::now_v7();
    let (auth, revoked) = auth_fixture(player).await;
    let mut state = AppState::new(Some(pool.clone()))
        .with_auth(
            auth_session::AuthSessions::new(auth.clone(), ORG.into(), "fixture-publishable".into())
                .with_pool(Some(pool.clone())),
        )
        .with_erasure(Some(AuthErasure::new(
            auth,
            ORG.into(),
            "fixture-private".into(),
        )));
    state.native.guest_key = Some(GuestKey(vec![7; 32]));
    let app = crate::router(state.clone());
    let (status, list) = call(&app, "/v1/daily", Method::GET, None, false, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["gameSlugs"].as_array().unwrap().len(), 19);
    let today = product_day_key(Utc::now());
    assert_eq!(list["dayKey"], today.to_string());
    let puzzle: uuid::Uuid = sqlx::query_scalar(
        "INSERT INTO daily_puzzles (game_slug,difficulty,puzzle_date,puzzle_data,solution) VALUES ('nonogram','medium',$1,'{}','{\"grid\":[[true,false],[false,true]]}') RETURNING id")
        .bind(today.and_hms_opt(0,0,0).unwrap()).fetch_one(&pool).await.unwrap();
    let (status, issued) = call(
        &app,
        "/v1/guest/native-session",
        Method::POST,
        None,
        false,
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{issued}");
    let guest = issued["guestToken"].as_str().unwrap();
    let start = "/puzzled.v1.PuzzleService/StartDaily";
    let request = json!({"gameSlug":"nonogram", "puzzleDate":today});
    let mut tampered = guest.to_string();
    tampered.replace_range(3..4, if &guest[3..4] == "A" { "B" } else { "A" });
    let (status, body) = call(
        &app,
        start,
        Method::POST,
        Some(&tampered),
        false,
        request.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    let (status, body) = call(
        &app,
        start,
        Method::POST,
        Some(guest),
        false,
        request.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["daily"]["puzzleId"], puzzle.to_string());
    assert!(body["daily"].get("solution").is_none());
    let started: chrono::DateTime<Utc> =
        sqlx::query_scalar("SELECT started_at FROM native_daily_starts")
            .fetch_one(&pool)
            .await
            .unwrap();
    let (status, body) = call(&app, start, Method::POST, Some(guest), false, request).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        sqlx::query_scalar::<_, chrono::DateTime<Utc>>(
            "SELECT started_at FROM native_daily_starts"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        started
    );
    sqlx::query("UPDATE native_daily_starts SET started_at = started_at - interval '62 seconds'")
        .execute(&pool)
        .await
        .unwrap();
    let submit = "/puzzled.v1.PuzzleService/SubmitGuess";
    let mut solution = json!({"gameSlug":"nonogram","puzzleDate":today,"puzzleId":puzzle,"status":"won","attempts":1,
        "timeSpentMs":"1", "submissionJson":json!({"finalGrid":[[false,true],[true,false]],"errors":1}).to_string()});
    let (status, body) = call(
        &app,
        submit,
        Method::POST,
        Some(guest),
        false,
        solution.clone(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["message"], "ranked_elapsed_is_server_owned");
    solution["timeSpentMs"] = json!("0");
    let mut stale = solution.clone();
    stale["puzzleDate"] = json!(today.pred_opt().unwrap());
    let (status, body) = call(&app, submit, Method::POST, Some(guest), false, stale).await;
    assert_ne!(status, StatusCode::OK, "{body}");
    let mut invalid = solution.clone();
    invalid["submissionJson"] = json!("{\"finalGrid\":[[true,true],[false,false]]}");
    let (_, body) = call(&app, submit, Method::POST, Some(guest), false, invalid).await;
    assert_ne!(body["valid"], true, "{body}");
    assert!(body.get("error").is_some(), "{body}");
    let (status, body) = call(&app, submit, Method::POST, Some(guest), false, solution).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["valid"], true);
    let milliseconds: i32 = sqlx::query_scalar("SELECT time_spent_ms FROM game_sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(milliseconds >= 62_000, "{milliseconds}");

    let relaunched = crate::router(state);
    let progress = "/puzzled.v1.PuzzleService/GetTodayProgress";
    let (_, body) = call(
        &relaunched,
        progress,
        Method::POST,
        Some(guest),
        false,
        json!({}),
    )
    .await;
    assert!(body["games"]
        .as_array()
        .unwrap()
        .iter()
        .any(|g| g["gameSlug"] == "nonogram" && g["hasCompleted"] == true));
    let (status, body) = call(
        &relaunched,
        "/v1/guest/adopt",
        Method::POST,
        Some(guest),
        true,
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["movedSessions"], 1);
    let (status, _) = call(
        &relaunched,
        "/v1/guest/adopt",
        Method::POST,
        Some(guest),
        true,
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let streak = "/puzzled.v1.GamificationService/GetStreakInfo";
    let (status, body) = call(&relaunched, streak, Method::POST, None, true, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["info"]["currentStreak"], 1);
    let (status, _) = call(
        &relaunched,
        streak,
        Method::POST,
        Some(guest),
        false,
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    for (bearer, confirm, expected) in [
        (false, "DELETE", StatusCode::UNAUTHORIZED),
        (true, "WRONG", StatusCode::BAD_REQUEST),
        (true, "DELETE", StatusCode::ACCEPTED),
    ] {
        let (status, body) = call(
            &relaunched,
            "/v1/account",
            Method::DELETE,
            None,
            bearer,
            json!({"confirm":confirm}),
        )
        .await;
        assert_eq!(status, expected, "{body}");
    }
    assert!(revoked.load(Ordering::SeqCst));
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM game_sessions")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(total, 0);
    let (status, _) = call(
        &relaunched,
        "/v1/iap/account",
        Method::GET,
        None,
        true,
        json!({}),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn link_documents_only_publish_valid_signing_bindings() {
    let paths = [
        "/.well-known/apple-app-site-association",
        "/.well-known/assetlinks.json",
    ];
    let mut state = AppState::new(None);
    state.native.links = links::Links::from_settings(|_| Some("invalid".into()));
    let invalid = crate::router(state.clone());
    for (path, empty) in paths.into_iter().zip([json!({}), json!([])]) {
        let response = invalid
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["content-type"], "application/json");
        assert_eq!(body_json(response).await, empty);
    }
    let fingerprint = vec!["aB"; 32].join(":");
    state.native.links = links::Links::from_settings(|key| match key {
        "TRYIT_IOS_APP_ID_PREFIX" => Some("123456789A".into()),
        "TRYIT_ANDROID_SHA256_FINGERPRINTS" => Some(fingerprint.clone()),
        _ => None,
    });
    let app = crate::router(state);
    let (_, apple) = call(&app, paths[0], Method::GET, None, false, json!({})).await;
    let (_, android) = call(&app, paths[1], Method::GET, None, false, json!({})).await;
    assert_eq!(
        apple["applinks"]["details"][0]["appIDs"][0],
        "123456789A.fun.tryit.app"
    );
    assert_eq!(android[0]["target"]["package_name"], APP_ID);
    assert_eq!(
        android[0]["target"]["sha256_cert_fingerprints"][0],
        fingerprint.to_ascii_uppercase()
    );
}
