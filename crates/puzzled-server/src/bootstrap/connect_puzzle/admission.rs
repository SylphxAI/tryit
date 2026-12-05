use chrono::NaiveDate;
use connectrpc::{ConnectError, ErrorCode, RequestContext};
use tracing::warn;

use puzzled_core::identity_policy::guest_day_id::user_id_to_storage_uuid;

use super::{PuzzleConnectService, TRACE_TARGET};
use crate::bootstrap::identity::RequestAccess;
use puzzled_capabilities::billing::service::access as entitlement_access;
use puzzled_capabilities::puzzle_play::adapters::daily_free_picks::{self, Picks};

/// How a request for a puzzle was admitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Admission {
    /// Open without spending a pick: Plus, sales closed,
    /// or a game already picked today.
    Open,
    /// Today's game on a free pick not yet taken; active play claims it.
    FreePick,
}

/// Provenance for a pick claimed by this request; the verification header
/// marks it as a comparison start exactly as it marks a finish.
pub(super) fn pick_claim(
    ctx: &RequestContext,
    via: daily_free_picks::Via,
) -> daily_free_picks::Claim {
    daily_free_picks::Claim {
        via,
        comparison: puzzled_capabilities::shared::comparison::excluded(ctx.headers()),
    }
}

impl PuzzleConnectService {
    /// Admit a request for a puzzle (the Tryit Plus gate, the one admission
    /// point).
    ///
    /// A future day is refused so no one can read tomorrow's solution early.
    /// Today, any game the player has picked, or could still pick, is free to
    /// everyone, guests included, and that is decided without any billing
    /// read. A further game and every past day need Tryit Plus once it is on
    /// sale. While Money is not configured nothing is sold, so nothing is
    /// locked. An entitlement read that fails refuses paid play only.
    pub(super) async fn enforce_play_access(
        &self,
        ctx: &RequestContext,
        user_id: Option<&str>,
        game_slug: &str,
        date: NaiveDate,
        today: NaiveDate,
    ) -> Result<Admission, ConnectError> {
        if date > today {
            return Err(ConnectError::new(
                ErrorCode::InvalidArgument,
                "future_puzzle_date",
            ));
        }
        if (today - date).num_days() > puzzled_capabilities::daily_pipeline::ARCHIVE_DAYS {
            return Err(ConnectError::new(ErrorCode::NotFound, "puzzle_unavailable"));
        }
        let is_today = date == today;
        if is_today {
            match self.read_picks(ctx, user_id, game_slug, today).await {
                Ok(picks) => return self.admit_today_from_picks(user_id, picks).await,
                Err(error) => {
                    warn!(target: TRACE_TARGET, %error, "free pick read failed");
                    return Err(ConnectError::new(
                        ErrorCode::Unavailable,
                        "free_picks_unavailable",
                    ));
                }
            }
        }
        self.paid_access(user_id, is_today)
            .await
            .map(|()| Admission::Open)
    }

    pub(super) async fn admit_today_from_picks(
        &self,
        user_id: Option<&str>,
        picks: Picks,
    ) -> Result<Admission, ConnectError> {
        if picks.chosen {
            Ok(Admission::Open)
        } else if picks.open() {
            Ok(Admission::FreePick)
        } else {
            self.paid_access(user_id, true)
                .await
                .map(|()| Admission::Open)
        }
    }

    /// Today's picks for the request's players: the account and any guest
    /// cookie it has not adopted yet count as one set.
    async fn read_picks(
        &self,
        ctx: &RequestContext,
        user_id: Option<&str>,
        game_slug: &str,
        today: NaiveDate,
    ) -> Result<Picks, sqlx::Error> {
        let Some(pool) = &self.state.pool else {
            return Ok(Picks::default());
        };
        let player = user_id.and_then(user_id_to_storage_uuid);
        let players = player.as_slice();
        let hash = crate::bootstrap::identity::guest_credential_hash(ctx);
        daily_free_picks::read_for_request(pool, players, hash, today, game_slug).await
    }

    /// Take the pick a write was admitted on, inside the request's locked
    /// transaction. When the last pick went meanwhile (another tab), the game
    /// is open only through Tryit Plus.
    pub(super) async fn claim_free_pick(
        &self,
        access: &mut RequestAccess,
        user_id: Option<&str>,
        game_slug: &str,
        today: NaiveDate,
        how: daily_free_picks::Claim,
    ) -> Result<bool, ConnectError> {
        let player = access
            .primary()
            .and_then(|identity| user_id_to_storage_uuid(&identity.user_id));
        if self.state.pool.is_none() {
            return Ok(false);
        }
        let (Some(player), Some(connection)) = (player, access.connection()) else {
            return Err(ConnectError::new(
                ErrorCode::Internal,
                "free_pick_claim_failed",
            ));
        };
        match daily_free_picks::claim(connection, player, today, game_slug, how).await {
            Ok((true, guest_start)) => Ok(guest_start),
            Ok((false, _)) => self.paid_access(user_id, true).await.map(|()| false),
            Err(error) => {
                warn!(target: TRACE_TARGET, %error, "free pick claim failed");
                Err(ConnectError::new(
                    ErrorCode::Internal,
                    "free_pick_claim_failed",
                ))
            }
        }
    }

    /// The paid part of the gate: sales, the Plus entitlement, and the Money
    /// outage policy.
    async fn paid_access(&self, user_id: Option<&str>, is_today: bool) -> Result<(), ConnectError> {
        if matches!(self.state.try_sales_open().await, Ok(false)) {
            return Ok(());
        }
        let entitled = match (user_id, &self.state.pool) {
            (Some(uid), Some(pool)) => {
                match entitlement_access(pool, self.state.money.as_ref(), uid).await {
                    Ok(found) => found.entitled,
                    Err(error) => {
                        warn!(target: TRACE_TARGET, %error, "entitlement read failed; refusing paid play");
                        false
                    }
                }
            }
            _ => false,
        };
        if entitled {
            Ok(())
        } else {
            Err(ConnectError::new(
                ErrorCode::PermissionDenied,
                if is_today {
                    "plus_required"
                } else {
                    "plus_required_archive"
                },
            ))
        }
    }
}
