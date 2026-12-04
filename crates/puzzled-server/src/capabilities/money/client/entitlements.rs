use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::json;

use super::transport::redact_error;
use super::{Money, MoneyError};

/// Money's answer to one entitlement check.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Grant {
    pub entitled: bool,
    /// For a `limit` feature, the allowance the subject holds.
    pub limit: Option<u32>,
    /// When the answering grant ends; None for no end.
    pub ends_at: Option<DateTime<Utc>>,
}

impl Grant {
    /// The fail-closed answer.
    #[must_use]
    pub fn denied() -> Self {
        Self::default()
    }
}

#[derive(Deserialize)]
struct CheckResponse {
    entitled: Option<bool>,
    decision: Option<String>,
    #[serde(default)]
    limit: Option<String>,
    #[serde(default)]
    expire_time: Option<String>,
}

impl Money {
    /// Read the current authoritative entitlement. `feature` is a catalogue feature key.
    pub async fn try_check(&self, user_id: &str, feature: &str) -> Result<Grant, MoneyError> {
        let environment = self.environment_resource().await?;
        let body = self
            .traced_sdk(&[])
            .invoke(
                "money.entitlement_grants.check",
                json!({
                    "parent": environment,
                    "subject": {"end_user": user_id},
                    "feature": feature,
                }),
            )
            .await
            .map_err(|e| self.map_sdk_error(e))?;
        let parsed: CheckResponse = serde_json::from_value(body).map_err(|e| {
            MoneyError::Unavailable(format!(
                "unreadable answer: {}",
                redact_error(&e.to_string(), &self.secret_key)
            ))
        })?;
        let verified_grant = match (parsed.entitled, parsed.decision.as_deref()) {
            (Some(value), _) => value,
            (None, Some("not_entitled")) => false,
            _ => {
                return Err(MoneyError::Unavailable(
                    "missing entitlement decision".into(),
                ))
            }
        };
        let ends = parsed
            .expire_time
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|s| DateTime::parse_from_rfc3339(s).map(|t| t.with_timezone(&Utc)))
            .transpose()
            .map_err(|_| MoneyError::Unavailable("invalid grant expiration".into()))?;
        // An answer whose own end has passed grants nothing.
        let entitled = verified_grant && ends.is_none_or(|end| end > Utc::now());
        Ok(Grant {
            entitled,
            limit: parsed.limit.as_deref().and_then(|l| l.trim().parse().ok()),
            ends_at: ends,
        })
    }

    /// The entitlement answer for `feature`. Fails closed: a Money error
    /// answers [`Grant::denied`].
    pub async fn check(&self, user_id: &str, feature: &str) -> Grant {
        self.try_check(user_id, feature)
            .await
            .unwrap_or_else(|error| {
                tracing::warn!(%error, feature, "Money entitlement check failed");
                Grant::denied()
            })
    }
}
