//! Admission for expensive player writes. Read-only gameplay and probes never use these budgets.

use axum::{
    extract::State,
    http::{Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use connectrpc::Limits;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

const WINDOW: Duration = Duration::from_secs(60);
const MAX_KEYS: usize = 8192;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Lane {
    Play,
    Checkout,
    // Graded guesses already have a stricter per-player, per-board budget.
    Guess,
}

const ROUTES: &[(&str, Lane, usize)] = &[
    (
        "/puzzled.v1.PuzzleService/SubmitGuess",
        Lane::Play,
        64 * 1024,
    ),
    (
        "/puzzled.v1.PuzzleService/SubmitPractice",
        Lane::Play,
        64 * 1024,
    ),
    ("/puzzled.v1.PuzzleService/StartDaily", Lane::Play, 4 * 1024),
    (
        "/puzzled.v1.PuzzleService/RecordShareLanding",
        Lane::Play,
        4 * 1024,
    ),
    (
        "/puzzled.v1.PuzzleService/CheckGuess",
        Lane::Guess,
        4 * 1024,
    ),
    (
        "/puzzled.v1.PuzzleService/CheckPracticeGuess",
        Lane::Guess,
        4 * 1024,
    ),
    (
        "/puzzled.v1.BillingService/CreateCheckout",
        Lane::Checkout,
        8 * 1024,
    ),
    (
        "/puzzled.v1.BillingService/CreateCheckoutAttempt",
        Lane::Checkout,
        8 * 1024,
    ),
];

pub(super) fn configure(mut router: connectrpc::Router) -> connectrpc::Router {
    for (path, _, size) in ROUTES.iter().copied() {
        router = router.with_route_limits(
            path,
            Limits::default()
                .with_max_request_body_size(size + 5)
                .with_max_message_size(size),
        );
    }
    router
}

type Counters = HashMap<(Lane, String), u32>;

struct Inner {
    counters: Mutex<(Instant, Counters)>,
    checkout: Semaphore,
    play: Semaphore,
}

#[derive(Clone)]
pub(super) struct Budget(Arc<Inner>);

impl Default for Budget {
    fn default() -> Self {
        Self(Arc::new(Inner {
            counters: Mutex::new((Instant::now(), HashMap::new())),
            checkout: Semaphore::new(8),
            play: Semaphore::new(32),
        }))
    }
}

impl Budget {
    fn take(&self, lane: Lane, principal: String, now: Instant) -> bool {
        let ceiling = match lane {
            Lane::Play => 120,
            Lane::Checkout => 12,
            Lane::Guess => return true,
        };
        let Ok(mut window) = self.0.counters.lock() else {
            return false;
        };
        if now.duration_since(window.0) >= WINDOW {
            *window = (now, HashMap::new());
        }
        let key = (lane, principal);
        if window.1.len() >= MAX_KEYS && !window.1.contains_key(&key) {
            return false;
        }
        let count = window.1.entry(key).or_default();
        if *count >= ceiling {
            return false;
        }
        *count += 1;
        true
    }
}

pub(super) async fn admit(
    State(budget): State<Budget>,
    request: axum::extract::Request,
    next: Next,
) -> Response {
    let Some((_, lane, _)) = ROUTES
        .iter()
        .copied()
        .find(|(path, _, _)| *path == request.uri().path())
    else {
        return next.run(request).await;
    };
    if request.method() != Method::POST {
        return next.run(request).await;
    }
    let refused = || {
        (StatusCode::TOO_MANY_REQUESTS, [("retry-after", "1")], Json(serde_json::json!({"code":"resource_exhausted", "message":"write_budget_exhausted"}))).into_response()
    };
    let semaphore = match lane {
        Lane::Play | Lane::Guess => &budget.0.play,
        Lane::Checkout => &budget.0.checkout,
    };
    let Ok(_permit) = semaphore.try_acquire() else {
        return refused();
    };
    let headers = request.headers();
    let player = super::identity::verify(headers).ok().map(|id| id.user_id).or_else(|| {
        headers.get(puzzled_capabilities::identity_access::adapters::guest_credentials::VERIFIED_GUEST_HEADER)
            .and_then(|v| v.to_str().ok()).map(|value| format!("guest:{value}"))
    });
    if player.is_some_and(|id| !budget.take(lane, id, Instant::now())) {
        return refused();
    }
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkout_budget_resets_and_never_charges_other_players_or_play() {
        let b = Budget::default();
        let now = Instant::now();
        for _ in 0..12 {
            assert!(b.take(Lane::Checkout, "a".into(), now));
        }
        assert!(!b.take(Lane::Checkout, "a".into(), now));
        assert!(b.take(Lane::Checkout, "b".into(), now));
        assert!(b.take(Lane::Play, "a".into(), now));
        assert!(b.take(Lane::Checkout, "a".into(), now + WINDOW));
    }
}
