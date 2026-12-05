//! Sylphx Auth end-user sessions through the real router, against a fake Auth.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::body::Body;
use axum::extract::Query;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::capabilities::identity_access::adapters::auth_session::{
    encode_identity, AuthSessions, VERIFIED_IDENTITY_HEADER,
};
use crate::capabilities::identity_access::adapters::platform_jwt::VerifiedIdentity;
use crate::{router, AppState};

const GOOD: &str = "identity_org_session_good";
/// A valid session of another tenant's Auth instance.
const FOREIGN: &str = "identity_org_session_foreign";
const KEY: &str = "sk_test_caller";
const ORG: &str = "organization-0199aa10-7b2c-7d3e-8f00-00000000c0de";

async fn spawn_fake_auth(calls: Arc<AtomicUsize>) -> String {
    let app = Router::new().route(
        "/v1/sessions/current",
        get(move |headers: HeaderMap| {
            let calls = calls.clone();
            async move {
                calls.fetch_add(1, Ordering::SeqCst);
                let bearer = headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                let agent = headers
                    .get("user-agent")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("");
                if headers
                    .get("x-sylphx-caller-key")
                    .and_then(|v| v.to_str().ok())
                    != Some(KEY)
                {
                    return (
                        StatusCode::UNAUTHORIZED,
                        Json(json!({"error": "caller key required"})),
                    );
                }
                let project = if bearer == format!("Bearer {GOOD}") {
                    Some(ORG)
                } else if bearer == format!("Bearer {FOREIGN}") {
                    Some("organization-0199aa10-7b2c-7d3e-8f00-00000000bad0")
                } else {
                    None
                };
                if let (Some(project), "Browser/1.0") = (project, agent) {
                    (
                        StatusCode::OK,
                        Json(json!({"session": {"principal": {
                        "principal_id": "principal-0199aa10-7b2c-7d3e-8f00-1234567890ab",
                        "project_id": project,
                        "display_name": "Ada", "primary_email": "ada@example.com",
                        "state": "active"}}})),
                    )
                } else {
                    (
                        StatusCode::UNAUTHORIZED,
                        Json(json!({"error": "unauthenticated"})),
                    )
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

async fn subscription(app: &Router, headers: &[(&str, String)]) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(Method::POST)
        .uri("/puzzled.v1.BillingService/GetSubscription")
        .header("content-type", "application/json");
    if !headers.iter().any(|(name, _)| *name == "user-agent") {
        request = request.header("user-agent", "Browser/1.0");
    }
    for (name, value) in headers {
        request = request.header(*name, value);
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from("{}")).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn auth_sessions_sign_players_in_and_forged_headers_do_not() {
    let calls = Arc::new(AtomicUsize::new(0));
    let base = spawn_fake_auth(calls.clone()).await;
    let app = router(AppState::new(None).with_auth(AuthSessions::new(
        base.clone(),
        ORG.into(),
        KEY.into(),
    )));

    // The web's session cookie is verified with Auth.
    let cookie = ("cookie", format!("x=1; puzzled_session={GOOD}"));
    let (status, body) = subscription(&app, std::slice::from_ref(&cookie)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // A bearer works too, and the answer is cached (one Auth call so far).
    let (status, _) = subscription(&app, &[("authorization", format!("Bearer {GOOD}"))]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "second check is served from cache"
    );

    // A session Auth refuses is not signed in.
    let bad = (
        "cookie",
        "puzzled_session=identity_org_session_revoked".to_string(),
    );
    let (status, _) = subscription(&app, &[bad]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // The same session from another User-Agent is refused (Auth binds it).
    let (status, _) = subscription(
        &app,
        &[
            ("authorization", format!("Bearer {GOOD}")),
            ("user-agent", "Other/2.0".to_string()),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // A live session of another tenant's Auth instance is not signed in.
    let (status, _) = subscription(&app, &[("authorization", format!("Bearer {FOREIGN}"))]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Without our own instance id configured, no session is accepted.
    let unset = router(AppState::new(None).with_auth(AuthSessions::new(
        base.clone(),
        String::new(),
        KEY.into(),
    )));
    let (status, _) = subscription(&unset, &[("authorization", format!("Bearer {GOOD}"))]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Without the caller key, Auth is never called and no session is accepted.
    let calls_before = calls.load(Ordering::SeqCst);
    let keyless =
        router(AppState::new(None).with_auth(AuthSessions::new(base, ORG.into(), String::new())));
    let (status, _) = subscription(&keyless, &[("authorization", format!("Bearer {GOOD}"))]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(calls.load(Ordering::SeqCst), calls_before);

    // A client cannot set the internal header itself.
    let forged = encode_identity(&VerifiedIdentity {
        user_id: "0199aa10-7b2c-7d3e-8f00-1234567890ab".into(),
        display_name: None,
        email: None,
        actor: None,
    })
    .unwrap();
    let (status, _) = subscription(
        &app,
        &[(
            VERIFIED_IDENTITY_HEADER,
            forged.to_str().unwrap().to_string(),
        )],
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// The Auth subject to player map against a real database: both subject forms
/// reach the same player, the new form is never decoded, and the id map export
/// links a player whose subject changed while they were away.
#[tokio::test]
async fn both_auth_subject_forms_reach_the_same_player() {
    use puzzled_capabilities::identity_access::adapters::auth_subjects::{
        player_for, LINK_FROM_ID_MAP, SPLIT_PLAYERS_AFTER_LINK,
    };
    let Some(pool) = crate::test_support::fresh_database().await else {
        return;
    };
    const OLD: &str = "principal-0199aa10-7b2c-7d3e-8f00-1234567890ab";
    const NEW: &str = "usr_01kmp4wyhhfgxsyrjvh8e0tkkf";
    let existing = uuid::Uuid::parse_str("0199aa10-7b2c-7d3e-8f00-1234567890ab").unwrap();

    // Today's form keeps the player id Puzzled always derived, now as a row.
    assert_eq!(player_for(&pool, OLD, None).await.unwrap(), existing);
    assert_eq!(player_for(&pool, OLD, None).await.unwrap(), existing);

    // After Auth's cut the new form, with the legacy subject, is the same player.
    assert_eq!(player_for(&pool, NEW, Some(OLD)).await.unwrap(), existing);
    // And stays so without it.
    assert_eq!(player_for(&pool, NEW, None).await.unwrap(), existing);

    // A new person gets a fresh UUIDv7, stable across sign-ins.
    let fresh = player_for(&pool, "usr_01kmp4wyhhfgxsyrjvh8e0tkkg", None)
        .await
        .unwrap();
    assert_eq!(fresh.get_version_num(), 7);
    assert_eq!(
        player_for(&pool, "usr_01kmp4wyhhfgxsyrjvh8e0tkkg", None)
            .await
            .unwrap(),
        fresh
    );

    // A player away through the cut: linked from the id map export. One who
    // was first seen in the new form without the legacy subject is listed.
    let away_old = "principal-0199aa10-7b2c-7d3e-8f00-00000000000a";
    let away_new = "usr_01kmp4wyhhfgxsyrjvh8e0t00a";
    let split_old = "principal-0199aa10-7b2c-7d3e-8f00-00000000000b";
    let split_new = "usr_01kmp4wyhhfgxsyrjvh8e0t00b";
    let split_player = player_for(&pool, split_new, None).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("CREATE TEMP TABLE id_map_import (old_text text, new_text text) ON COMMIT DROP")
        .execute(&mut *tx)
        .await
        .unwrap();
    for (old, new) in [(OLD, NEW), (away_old, away_new), (split_old, split_new)] {
        sqlx::query("INSERT INTO id_map_import VALUES ($1, $2)")
            .bind(old)
            .bind(new)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    sqlx::query(LINK_FROM_ID_MAP)
        .execute(&mut *tx)
        .await
        .unwrap();
    let split: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT old_text, new_text FROM ({SPLIT_PLAYERS_AFTER_LINK}) q"
    )))
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(split, [(split_old.to_string(), split_new.to_string())]);
    assert_eq!(
        player_for(&pool, away_new, None).await.unwrap(),
        uuid::Uuid::parse_str("0199aa10-7b2c-7d3e-8f00-00000000000a").unwrap()
    );
    assert_eq!(
        player_for(&pool, split_new, None).await.unwrap(),
        split_player
    );
}

const ADMIN_ORG: &str = "cor_ops_fixture";
const OTHER_ORG: &str = "cor_player_workspace_fixture";
const ADMIN_RPC: &str = "/puzzled.v1.AdminService/GetSettings";
const FREEZE_RPC: &str = "/puzzled.v1.GamificationService/AddStreakFreezes";

async fn spawn_membership_auth(membership: Arc<std::sync::Mutex<Option<Value>>>) -> String {
    let app = Router::new().route(
        "/v1/sessions/current",
        get(
            move |headers: HeaderMap,
                  Query(query): Query<std::collections::HashMap<String, String>>| {
                let membership = membership.clone();
                async move {
                    if headers
                        .get("x-sylphx-caller-key")
                        .and_then(|v| v.to_str().ok())
                        != Some(KEY)
                        || headers.get("user-agent").and_then(|v| v.to_str().ok())
                            != Some("Browser/1.0")
                    {
                        return (StatusCode::UNAUTHORIZED, Json(Value::Null));
                    }
                    let token = headers
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.strip_prefix("Bearer "));
                    let project = match token {
                        Some(GOOD | DELEGATED | FRESH_DELEGATION) => ORG,
                        Some(FOREIGN) => "organization-0199aa10-7b2c-7d3e-8f00-00000000bad0",
                        _ => return (StatusCode::UNAUTHORIZED, Json(Value::Null)),
                    };
                    let mut body = json!({"session": { "principal": {
                        "principal_id": "principal-0199aa10-7b2c-7d3e-8f00-1234567890ab",
                        "project_id": project,
                        "state": "active",
                    }}});
                    let fresh = !query.is_empty();
                    if token == Some(DELEGATED) || (token == Some(FRESH_DELEGATION) && fresh) {
                        body["session"]["act"] = Value::Null;
                    }
                    if fresh {
                        assert_eq!(query.len(), 1);
                        assert_eq!(
                            query.get("customer_organization").map(String::as_str),
                            Some(ADMIN_ORG)
                        );
                        let membership = membership.lock().unwrap().clone();
                        let Some(membership) = membership else {
                            return (StatusCode::FORBIDDEN, Json(json!({"code": "NOT_A_MEMBER"})));
                        };
                        body["membership"] = membership;
                    }
                    (StatusCode::OK, Json(body))
                }
            },
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

const DELEGATED: &str = "identity_org_session_delegated";
const FRESH_DELEGATION: &str = "identity_org_session_fresh_delegation";

async fn privileged_rpc(app: &Router, path: &str, token: &str) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(path)
                .header("content-type", "application/json")
                .header("user-agent", "Browser/1.0")
                // Match the browser's session transport.
                .header("cookie", format!("puzzled_session={token}"))
                .body(Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn admin_rpc_requires_a_live_admin_role_on_the_configured_auth_customer_organization() {
    let admin = json!({"customer_organization": ADMIN_ORG, "roles": ["member", "admin"]});
    let membership = Arc::new(std::sync::Mutex::new(Some(admin.clone())));
    let base = spawn_membership_auth(membership.clone()).await;
    let auth = AuthSessions::new(base, ORG.into(), KEY.into());
    let unbound = router(AppState::new(None).with_auth(auth.clone()));
    assert_eq!(
        privileged_rpc(&unbound, ADMIN_RPC, GOOD).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        subscription(&unbound, &[("cookie", format!("puzzled_session={GOOD}"))])
            .await
            .0,
        StatusCode::OK
    );

    let app =
        router(AppState::new(None).with_auth(auth.with_admin_customer_organization(ADMIN_ORG)));
    // A verified role reaches the store. No store is configured in this test.
    let (status, body) = privileged_rpc(&app, ADMIN_RPC, GOOD).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["message"], "database_unavailable");

    // Both the cached identity and the fresh membership response are checked for delegation.
    for token in [DELEGATED, FRESH_DELEGATION] {
        let (status, body) = privileged_rpc(&app, ADMIN_RPC, token).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{token}");
        assert_eq!(body["message"], "admin_scope_required");
    }
    assert_eq!(
        privileged_rpc(&app, ADMIN_RPC, FOREIGN).await.0,
        StatusCode::UNAUTHORIZED
    );

    // Same token and router: revoking the role takes effect even though the
    // normal sign-in identity is still cached.
    for (case, result) in [
        (
            "ordinary member",
            Some(json!({"customer_organization": ADMIN_ORG, "roles": ["member"]})),
        ),
        ("not a member", None),
        (
            "other workspace",
            Some(json!({"customer_organization": OTHER_ORG, "roles": ["admin"]})),
        ),
        ("missing organization", Some(json!({"roles": ["admin"]}))),
        (
            "noncanonical role",
            Some(
                json!({"customer_organization": ADMIN_ORG, "roles": ["owner", "Admin", "platform:admin"]}),
            ),
        ),
        (
            "malformed roles",
            Some(json!({"customer_organization": ADMIN_ORG, "roles": ["admin", true]})),
        ),
    ] {
        *membership.lock().unwrap() = result;
        let (status, body) = privileged_rpc(&app, ADMIN_RPC, GOOD).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{case}");
        assert_eq!(body["message"], "admin_scope_required", "{case}");
    }
    // A privileged method outside the AdminService must use the same gate.
    assert_eq!(
        privileged_rpc(&app, FREEZE_RPC, GOOD).await.0,
        StatusCode::FORBIDDEN
    );
}
