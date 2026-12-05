//! Application state composition root piece.

use std::time::Instant;

use sqlx::PgPool;

use super::compute_ticks::TickAudienceOrigin;

use crate::capabilities::identity_access::adapters::auth_erasure::AuthErasure;
use crate::capabilities::identity_access::adapters::auth_session::AuthSessions;
use crate::capabilities::preferences::unsubscribe::UnsubscribeTokens;
use crate::capabilities::tryit_conversions::TryitReporter;
use puzzled_capabilities::money::{pricing, Money, MoneyError};
use sylphx::auth::verify::CALLBACK_RECEIPT_JWKS_URL;

#[derive(Clone)]
pub struct AppState {
    started_at: Instant,
    pub pool: Option<PgPool>,
    /// Dedicated signed-link verifier; missing key refuses unsubscribe.
    pub unsubscribe: Option<UnsubscribeTokens>,
    /// Sylphx Money, when configured: entitlements, checkout and prices.
    pub money: Option<Money>,
    pub(crate) money_required: bool,
    pub(crate) native: super::native::NativeConfig,
    /// Sylphx Auth end-user session checks.
    pub auth: AuthSessions,
    /// Deleting a player's Sylphx Auth sign-in (privacy request). None until
    /// Enable Auth binds the instance keys: account erasure then refuses,
    /// rather than leaving a live sign-in behind.
    pub erasure: Option<AuthErasure>,
    /// Published key endpoint for the SDK's callback verifier.
    pub tick_jwks_url: String,
    /// Absent or malformed bindings disable callback admission only.
    pub(crate) tick_audience_origin: Option<TickAudienceOrigin>,
    /// Reports Tryit-referred sign-ups and purchases back to Tryit. None
    /// without `SYLPHX_API_KEY`: conversions are then queued and wait.
    pub tryit: Option<TryitReporter>,
}

impl AppState {
    #[must_use]
    pub fn new(pool: Option<PgPool>) -> Self {
        Self {
            started_at: Instant::now(),
            unsubscribe: UnsubscribeTokens::from_env(),
            auth: AuthSessions::from_env().with_pool(pool.clone()),
            erasure: AuthErasure::from_env(),
            pool,
            money: None,
            money_required: std::env::var("SYLPHX_ENVIRONMENT_TYPE")
                .is_ok_and(|environment| environment.eq_ignore_ascii_case("production")),
            native: super::native::NativeConfig::from_env(),
            tick_jwks_url: std::env::var("COMPUTE_TICK_RECEIPT_JWKS_URL")
                .ok()
                .filter(|url| !url.trim().is_empty())
                .unwrap_or_else(|| CALLBACK_RECEIPT_JWKS_URL.to_owned()),
            tick_audience_origin: std::env::var("SYLPHX_SERVICE_PRIVATE_ORIGIN")
                .ok()
                .and_then(|raw| TickAudienceOrigin::from_private_origin(&raw)),
            tryit: TryitReporter::from_env(),
        }
    }

    #[must_use]
    pub fn with_tick_jwks_url(mut self, url: String) -> Self {
        self.tick_jwks_url = url;
        self
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn with_tick_private_origin(mut self, raw: Option<&str>) -> Self {
        self.tick_audience_origin = raw.and_then(TickAudienceOrigin::from_private_origin);
        self
    }

    #[must_use]
    pub fn with_tryit(mut self, tryit: Option<TryitReporter>) -> Self {
        self.tryit = tryit;
        self
    }

    #[must_use]
    pub fn with_auth(mut self, auth: AuthSessions) -> Self {
        self.auth = auth;
        self
    }

    #[must_use]
    pub fn with_erasure(mut self, erasure: Option<AuthErasure>) -> Self {
        self.erasure = erasure;
        self
    }

    #[must_use]
    pub fn with_money(mut self, money: Option<Money>) -> Self {
        self.money = money;
        self
    }

    /// Puzzled Plus is on sale: Money is configured and its catalogue sells at
    /// least one Puzzled plan. This is a presentation/purchase availability
    /// signal, never a play-access decision.
    pub async fn sales_open(&self) -> bool {
        match self.try_sales_open().await {
            Ok(open) => open,
            Err(error) => {
                tracing::warn!(%error, "Money catalogue read failed; hiding offers");
                false
            }
        }
    }

    /// Distinguish a closed catalogue from an unreadable one for paid-only play.
    pub(super) async fn try_sales_open(&self) -> Result<bool, MoneyError> {
        let Some(money) = &self.money else {
            return if self.money_required {
                Err(MoneyError::Unavailable("Money binding is missing".into()))
            } else {
                Ok(false)
            };
        };
        let catalog = money.catalog().await?;
        Ok(!pricing::plans(&catalog).is_empty())
    }

    #[must_use]
    pub fn uptime_secs(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An outage hides purchase offers without establishing a play policy.
    #[tokio::test]
    async fn a_missing_production_binding_is_not_a_closed_catalogue() {
        let state = AppState {
            money_required: true,
            ..AppState::new(None)
        };
        assert!(state.try_sales_open().await.is_err());
        assert!(!state.sales_open().await);
    }

    #[tokio::test]
    async fn money_unreachable_is_not_an_authoritative_sales_closure() {
        let money = Money::new("http://127.0.0.1:9/env", "sk_test", "https://puzzled.test");
        let state = AppState::new(Some(
            PgPool::connect_lazy("postgres://u@127.0.0.1:9/d").unwrap(),
        ))
        .with_money(Some(money));
        assert!(state.try_sales_open().await.is_err());
        assert!(!state.sales_open().await);
    }
}
