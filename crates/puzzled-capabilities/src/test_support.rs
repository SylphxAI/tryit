//! Shared scratch Postgres fixture for capability and server integration tests.
//! Needs `PUZZLED_TEST_DATABASE_URL` (CI sets it and `PUZZLED_REQUIRE_DB_TESTS=1`,
//! so a missing database fails there instead of skipping).

use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

pub async fn fresh_database() -> Option<PgPool> {
    let Ok(admin_url) = std::env::var("PUZZLED_TEST_DATABASE_URL") else {
        assert!(
            std::env::var("PUZZLED_REQUIRE_DB_TESTS").is_err(),
            "PUZZLED_TEST_DATABASE_URL is required here"
        );
        eprintln!("skipping database test: PUZZLED_TEST_DATABASE_URL is not set");
        return None;
    };
    let admin = match PgPoolOptions::new()
        .max_connections(1)
        .connect(&admin_url)
        .await
    {
        Ok(pool) => pool,
        Err(error) => panic!("connect scratch postgres admin pool: {error}"),
    };
    let name = format!("puzzled_test_{}", uuid::Uuid::now_v7().simple());
    if let Err(error) = sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
        .execute(&admin)
        .await
    {
        panic!("create scratch database {name}: {error}");
    }
    let mut url = match reqwest::Url::parse(&admin_url) {
        Ok(parsed) => parsed,
        Err(error) => panic!("parse PUZZLED_TEST_DATABASE_URL: {error}"),
    };
    url.set_path(&format!("/{name}"));
    let pool = match PgPoolOptions::new()
        .max_connections(4)
        .connect(url.as_str())
        .await
    {
        Ok(pool) => pool,
        Err(error) => panic!("connect scratch database {name}: {error}"),
    };
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/puzzled/atlas/migrations");
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) => panic!("read migrations dir {}: {error}", dir.display()),
    };
    let mut files: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "sql"))
        .collect();
    files.sort();
    for file in files {
        let sql = match std::fs::read_to_string(&file) {
            Ok(sql) => sql,
            Err(error) => panic!("read migration {}: {error}", file.display()),
        };
        if let Err(error) = sqlx::raw_sql(sqlx::AssertSqlSafe(sql)).execute(&pool).await {
            panic!("{}: {error}", file.display());
        }
    }
    Some(pool)
}
