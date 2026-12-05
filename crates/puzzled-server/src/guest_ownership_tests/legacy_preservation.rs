use super::support::{bootstrap, request};
use crate::test_support::fresh_database;
use crate::{router, AppState};
use axum::http::StatusCode;
use puzzled_capabilities::identity_access::adapters::guest_credentials;
use serde_json::{json, Value};
use uuid::Uuid;

async fn snapshot(pool: &sqlx::PgPool) -> Value {
    sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'sessions', (SELECT jsonb_agg(to_jsonb(s)) FROM game_sessions s),
            'freezes', (SELECT jsonb_agg(to_jsonb(f)) FROM streak_freeze_uses f),
            'shares', (SELECT jsonb_agg(to_jsonb(r)) FROM result_shares r),
            'landings', (SELECT jsonb_agg(to_jsonb(l)) FROM share_landings l),
            'credentials', (SELECT jsonb_agg(to_jsonb(c)) FROM guest_credentials c)
        )",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

pub(super) async fn bootstrap_refuses_ownership_metadata_and_preserves_progress() {
    const ORIGIN: &str = "https://puzzled.gg";
    let Some(pool) = fresh_database().await else {
        return;
    };
    let legacy = Uuid::now_v7();
    let share = Uuid::now_v7();
    sqlx::query("INSERT INTO game_sessions(user_id,game_slug,status,attempts,mode,is_ritual,day_key) VALUES($1,'word-guess','won',2,'daily',true,'2026-09-01')")
        .bind(legacy).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO streak_freeze_uses(user_id,day_key) VALUES($1,'2026-09-02')")
        .bind(legacy)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO result_shares(id,user_id,game_slug,day_key,status,attempts) VALUES($1,$2,'word-guess','2026-09-01','won',2)")
        .bind(share).bind(legacy).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO share_landings(user_id,share_id,day_key) VALUES($1,$2,'2026-09-02')")
        .bind(Uuid::now_v7())
        .bind(share)
        .execute(&pool)
        .await
        .unwrap();
    let known_cookie = guest_credentials::issue(&pool).await.unwrap();
    let known_pair = known_cookie.split(';').next().unwrap();
    let app = router(AppState::new(Some(pool.clone())));
    let before = snapshot(&pool).await;

    let (status, _, cookies) = bootstrap(&app, ORIGIN, None, json!({"metadata": legacy})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(cookies.is_empty());
    assert_eq!(snapshot(&pool).await, before);

    // Browsers can still carry old metadata. Issuance neither attaches its
    // rows to the new credential nor expires the browser's lookup reference.
    let stale_cookie = format!("stale_progress_reference={legacy}");
    let (status, body, cookies) = bootstrap(&app, ORIGIN, Some(&stale_cookie), json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"issued": true}));
    assert_eq!(cookies.len(), 1);
    let pair = cookies[0].split(';').next().unwrap();
    assert!(pair.starts_with("__Host-puzzled_guest="));
    let (status, _, cookies) =
        bootstrap(&app, ORIGIN, Some(known_pair), json!({"metadata": legacy})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(cookies.is_empty());
    assert_eq!(snapshot(&pool).await, before);
    assert_eq!(
        request(
            &app,
            "/puzzled.v1.StatsService/GetHistory",
            Some(pair),
            None,
            None
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED,
    );
    assert_eq!(snapshot(&pool).await, before);
    pool.close().await;
}
