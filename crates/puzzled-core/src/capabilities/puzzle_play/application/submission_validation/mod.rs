//! Server-authoritative submission validation dispatch (ADR-170).
//!
//! Every game's final submission is validated against the puzzle the server
//! served (stored content or deterministic generation). Solutions never leave
//! the server; clients never supply scores or verdicts.
//!
//! Each adapter mirrors the client's `endGame` data shape (see
//! `apps/puzzled/src/games/*`) and the game's stored solution shape, then
//! delegates to the per-game pure kernel.

use serde_json::Value;

use crate::capabilities::puzzle_play::domain::scoring::SubmissionStatus;

pub(in crate::capabilities::puzzle_play) mod logic;
pub(in crate::capabilities::puzzle_play) mod numbers;
pub(in crate::capabilities::puzzle_play) mod spatial;
pub(in crate::capabilities::puzzle_play) mod word_deduction;
pub(in crate::capabilities::puzzle_play) mod word_grid;
pub(in crate::capabilities::puzzle_play) mod wordplay;

/// Full client submission envelope (endGame) passed to validation.
#[derive(Debug, Clone)]
pub struct SubmissionEnvelope {
    pub status: SubmissionStatus,
    pub attempts: u32,
    pub time_spent_ms: u64,
    pub data: Value,
}

/// Common verdict produced by every game adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubmissionVerdict {
    pub valid: bool,
    pub status: Option<SubmissionStatus>,
    pub score: Option<u32>,
    pub error: Option<String>,
}

impl SubmissionVerdict {
    fn invalid(error: impl Into<String>) -> Self {
        Self {
            valid: false,
            status: None,
            score: None,
            error: Some(error.into()),
        }
    }

    fn valid(status: SubmissionStatus, score: u32) -> Self {
        Self {
            valid: true,
            status: Some(status),
            score: Some(score),
            error: None,
        }
    }
}

fn status_from_wl(
    status: crate::capabilities::puzzle_play::domain::wordle_eval::SubmissionStatus,
) -> SubmissionStatus {
    match status {
        crate::capabilities::puzzle_play::domain::wordle_eval::SubmissionStatus::Won => {
            SubmissionStatus::Won
        }
        crate::capabilities::puzzle_play::domain::wordle_eval::SubmissionStatus::Lost => {
            SubmissionStatus::Lost
        }
    }
}

use super::super::registry::game;

/// True when SubmitGuess has a server validator for this slug (or inbound alias).
#[must_use]
pub fn has_server_validator(game_slug: &str) -> bool {
    game(game_slug).is_some()
}

/// Validate a final submission for a served puzzle.
///
/// `puzzle_data` and `solution` are the JSON the server holds for the served
/// puzzle (never sent to clients); `submission` is the client's `endGame.data`.
pub fn validate_submission(
    game_slug: &str,
    puzzle_data: &Value,
    solution: &Value,
    env: &SubmissionEnvelope,
) -> SubmissionVerdict {
    match game(game_slug) {
        Some(game) => (game.validate)(puzzle_data, solution, env),
        None => {
            let other =
                crate::capabilities::puzzle_play::domain::game_slugs::canonicalize_game_slug(
                    game_slug,
                );
            SubmissionVerdict::invalid(format!("unsupported game slug: {other}"))
        }
    }
}

fn claimed_wl(
    status: SubmissionStatus,
) -> crate::capabilities::puzzle_play::domain::wordle_eval::SubmissionStatus {
    match status {
        SubmissionStatus::Won => {
            crate::capabilities::puzzle_play::domain::wordle_eval::SubmissionStatus::Won
        }
        SubmissionStatus::Lost => {
            crate::capabilities::puzzle_play::domain::wordle_eval::SubmissionStatus::Lost
        }
    }
}

#[cfg(test)]
mod tests;
