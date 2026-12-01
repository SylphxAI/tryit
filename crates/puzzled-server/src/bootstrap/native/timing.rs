use chrono::{DateTime, NaiveDate, Utc};
use connectrpc::{ConnectError, ErrorCode};
use sqlx::PgConnection;
use uuid::Uuid;

fn unavailable(err: sqlx::Error) -> ConnectError {
    tracing::warn!(%err, "ranked daily clock unavailable");
    ConnectError::new(ErrorCode::Unavailable, "ranked_clock_unavailable")
}

pub(crate) async fn start_timer(
    connection: &mut PgConnection,
    player: Uuid,
    date: NaiveDate,
    game: &str,
    difficulty: Option<&str>,
) -> Result<(), ConnectError> {
    // Same transaction as starting play. Reloading never resets the clock.
    sqlx::query("INSERT INTO native_daily_starts (user_id, day_key, game_slug, difficulty) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING")
        .bind(player).bind(date).bind(game).bind(difficulty.unwrap_or_default()).execute(connection).await.map_err(unavailable)?;
    Ok(())
}

pub(crate) async fn elapsed(
    connection: &mut PgConnection,
    player: Uuid,
    date: NaiveDate,
    game: &str,
    difficulty: Option<&str>,
    finished_ms: i64,
) -> Result<u64, ConnectError> {
    let started: DateTime<Utc> = sqlx::query_scalar("SELECT started_at FROM native_daily_starts WHERE user_id = $1 AND day_key = $2 AND game_slug = $3 AND difficulty = $4")
        .bind(player).bind(date).bind(game).bind(difficulty.unwrap_or_default()).fetch_optional(connection).await.map_err(unavailable)?
        .ok_or_else(|| ConnectError::new(ErrorCode::FailedPrecondition, "ranked_start_required"))?;
    let millis = finished_ms.saturating_sub(started.timestamp_millis());
    // A finish request received before the server recorded the start is not a run.
    u64::try_from(millis)
        .ok()
        .map(|ms| ms.max(1))
        .ok_or_else(|| ConnectError::new(ErrorCode::FailedPrecondition, "ranked_start_required"))
}
