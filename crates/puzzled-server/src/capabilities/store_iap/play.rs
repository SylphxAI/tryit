//! Google credentials and product facts come only from Google's OAuth and
//! Android Publisher APIs. RTDN is a wakeup, never a purchase assertion.
use std::{future::Future, sync::Arc, time::Duration};

use chrono::{DateTime, Utc};
use jsonwebtoken::{
    decode, decode_header, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Mutex;
use uuid::Uuid;

use super::{Ownership, Purchase, Result, Sku, StoreError, APP_ID, PASS_MS};
const OAUTH_URL: &str = "https://oauth2.googleapis.com/token";
const PUBLISHER: &str = "https://androidpublisher.googleapis.com/androidpublisher/v3";
const GOOGLE_KEYS: &str = "https://www.googleapis.com/oauth2/v3/certs";

type OAuthToken = Option<(String, DateTime<Utc>)>;

#[derive(Clone)]
pub(crate) struct Play {
    http: reqwest::Client,
    service_email: String,
    key: EncodingKey,
    oauth: Arc<Mutex<OAuthToken>>,
    rtdn: Option<(String, String)>,
    sandbox: bool,
}

impl Play {
    pub(crate) fn from_settings(read: impl Fn(&str) -> Option<String>) -> Option<Self> {
        #[derive(Deserialize)]
        struct Credentials {
            client_email: String,
            private_key: String,
        }
        let settings: Credentials =
            serde_json::from_str(&read("TRYIT_PLAY_SERVICE_ACCOUNT_JSON")?).ok()?;
        let key = EncodingKey::from_rsa_pem(settings.private_key.as_bytes()).ok()?;
        let rtdn = read("TRYIT_PLAY_RTDN_AUDIENCE")
            .zip(read("TRYIT_PLAY_RTDN_EMAIL"))
            .filter(|(aud, email)| !aud.is_empty() && !email.is_empty());
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .ok()?;
        Some(Self {
            http,
            service_email: settings.client_email,
            key,
            oauth: Arc::default(),
            rtdn,
            sandbox: match read("TRYIT_PLAY_IAP_ENVIRONMENT").as_deref() {
                None | Some("Production") => false,
                Some("Sandbox") => true,
                _ => return None,
            },
        })
    }

    async fn oauth(&self) -> Result<String> {
        #[derive(Deserialize)]
        struct Token {
            access_token: String,
            expires_in: i64,
        }
        #[derive(Serialize)]
        struct Assertion<'a> {
            iss: &'a str,
            scope: &'static str,
            aud: &'static str,
            iat: i64,
            exp: i64,
        }
        let mut cache = self.oauth.lock().await;
        let now = Utc::now();
        if let Some((token, _)) = cache.as_ref().filter(|(_, deadline)| *deadline > now) {
            return Ok(token.clone());
        }
        let iat = now.timestamp();
        // External protocol boundary: Google OAuth service-account assertions
        // are RS256-only (Google-issued RSA key); not ours to rotate.
        let jwt = encode(
            &Header::new(Algorithm::RS256),
            &Assertion {
                iss: &self.service_email,
                scope: "https://www.googleapis.com/auth/androidpublisher",
                aud: OAUTH_URL,
                iat,
                exp: iat + 3600,
            },
            &self.key,
        )
        .map_err(|_| StoreError::Unavailable)?;
        // Both form values are URL-safe ASCII; do not honor a key file's token_uri.
        let response = self
            .http
            .post(OAUTH_URL)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(format!(
                "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion={jwt}"
            ))
            .send()
            .await
            .map_err(unavailable)?
            .error_for_status()
            .map_err(unavailable)?
            .json::<Token>()
            .await
            .map_err(unavailable)?;
        let deadline = now + chrono::TimeDelta::seconds(response.expires_in.clamp(60, 3600) - 30);
        *cache = Some((response.access_token.clone(), deadline));
        Ok(response.access_token)
    }

    pub(crate) fn provider(&self) -> &'static str {
        if self.sandbox {
            "google_sandbox"
        } else {
            "google"
        }
    }

    pub(crate) async fn authenticate_rtdn(&self, token: &str) -> Result<()> {
        let (audience, email) = self.rtdn.as_ref().ok_or(StoreError::Unavailable)?;
        let header = decode_header(token).map_err(|_| StoreError::Invalid)?;
        let kid = header
            .kid
            .filter(|kid| header.alg == Algorithm::RS256 && kid.len() <= 128)
            .ok_or(StoreError::Invalid)?;
        let keys = self
            .http
            .get(GOOGLE_KEYS)
            .send()
            .await
            .map_err(unavailable)?
            .error_for_status()
            .map_err(unavailable)?
            .json::<jsonwebtoken::jwk::JwkSet>()
            .await
            .map_err(unavailable)?;
        let key = keys
            .find(&kid)
            .and_then(|jwk| DecodingKey::from_jwk(jwk).ok())
            .ok_or(StoreError::Invalid)?;
        // External protocol boundary: Google Pub/Sub push OIDC tokens are
        // signed RS256 by Google's published certs; the algorithm is Google's.
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&[audience]);
        validation.set_issuer(&["https://accounts.google.com", "accounts.google.com"]);
        validation.set_required_spec_claims(&["exp", "aud", "iss", "sub"]);
        let claims = decode::<Value>(token, &key, &validation)
            .map_err(|_| StoreError::Invalid)?
            .claims;
        if claims["email"].as_str() != Some(email)
            || claims["email_verified"].as_bool() != Some(true)
        {
            return Err(StoreError::Invalid);
        }
        Ok(())
    }
}

fn unavailable(_: reqwest::Error) -> StoreError {
    StoreError::Unavailable
}

pub(crate) trait Publisher {
    fn subscription(&self, token: &str) -> impl Future<Output = Result<Subscription>> + Send;
    fn acknowledge(&self, token: &str, sku: &str) -> impl Future<Output = Result<()>> + Send;
}

impl Publisher for Play {
    async fn subscription(&self, token: &str) -> Result<Subscription> {
        let access = self.oauth().await?;
        let response = self
            .http
            .get(format!(
                "{PUBLISHER}/applications/{APP_ID}/purchases/subscriptionsv2/tokens/{token}"
            ))
            .bearer_auth(access)
            .send()
            .await
            .map_err(unavailable)?;
        if matches!(response.status().as_u16(), 400 | 404 | 410) {
            return Err(StoreError::Invalid);
        }
        response
            .error_for_status()
            .map_err(unavailable)?
            .json()
            .await
            .map_err(unavailable)
    }

    async fn acknowledge(&self, token: &str, sku: &str) -> Result<()> {
        self.http.post(format!("{PUBLISHER}/applications/{APP_ID}/purchases/subscriptions/{sku}/tokens/{token}:acknowledge"))
            .bearer_auth(self.oauth().await?).json(&json!({})).send().await.map_err(unavailable)?.error_for_status().map_err(unavailable)?;
        Ok(())
    }
}

pub(crate) fn valid_token(token: &str) -> bool {
    (1..=2048).contains(&token.len())
        && token
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
        && token != "."
        && token != ".."
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Subscription {
    subscription_state: String,
    acknowledgement_state: String,
    start_time: Option<DateTime<Utc>>,
    external_account_identifiers: Option<Account>,
    line_items: Vec<LineItem>,
    test_purchase: Option<Value>,
    linked_purchase_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Account {
    obfuscated_external_account_id: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LineItem {
    product_id: String,
    expiry_time: DateTime<Utc>,
    prepaid_plan: Option<Value>,
    auto_renewing_plan: Option<Value>,
    offer_details: Option<Offer>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Offer {
    base_plan_id: String,
}

pub(crate) struct VerifiedPlay {
    pub(crate) purchase: Purchase,
    pub(crate) ack: bool,
    pub(crate) replaces: Option<String>,
}

pub(crate) async fn verify(
    client: &impl Publisher,
    token: &str,
    now: DateTime<Utc>,
    sandbox: bool,
) -> Result<VerifiedPlay> {
    if !valid_token(token) {
        return Err(StoreError::Invalid);
    }
    let subscription = client.subscription(token).await?;
    if subscription.test_purchase.is_some() != sandbox || subscription.line_items.len() != 1 {
        return Err(StoreError::Invalid);
    }
    let item = &subscription.line_items[0];
    let sku = Sku::parse(&item.product_id).ok_or(StoreError::Invalid)?;
    let start = subscription.start_time.ok_or(StoreError::Invalid)?;
    let (starts, expires) = if sku == Sku::Pass {
        if item.prepaid_plan.is_none()
            || item.auto_renewing_plan.is_some()
            || item
                .offer_details
                .as_ref()
                .map(|offer| offer.base_plan_id.as_str())
                != Some("pass-3d")
        {
            return Err(StoreError::Invalid);
        }
        let starts = if subscription.linked_purchase_token.is_some() {
            start.max(item.expiry_time - chrono::TimeDelta::milliseconds(PASS_MS))
        } else {
            start
        };
        let expires = item.expiry_time.min(
            starts
                .checked_add_signed(chrono::TimeDelta::milliseconds(PASS_MS))
                .ok_or(StoreError::Invalid)?,
        );
        (starts, expires)
    } else {
        if item.auto_renewing_plan.is_none() || item.prepaid_plan.is_some() {
            return Err(StoreError::Invalid);
        }
        (start, item.expiry_time)
    };
    if starts >= expires {
        return Err(StoreError::Invalid);
    }
    let active = matches!(
        subscription.subscription_state.as_str(),
        "SUBSCRIPTION_STATE_ACTIVE"
            | "SUBSCRIPTION_STATE_IN_GRACE_PERIOD"
            | "SUBSCRIPTION_STATE_CANCELED"
    );
    let ack = active && subscription.acknowledgement_state == "ACKNOWLEDGEMENT_STATE_PENDING";
    if active && !ack && subscription.acknowledgement_state != "ACKNOWLEDGEMENT_STATE_ACKNOWLEDGED"
    {
        return Err(StoreError::Invalid);
    }
    Ok(VerifiedPlay {
        ack,
        replaces: subscription
            .linked_purchase_token
            .filter(|old| old != token && valid_token(old)),
        purchase: Purchase {
            provider: if sandbox { "google_sandbox" } else { "google" },
            receipt_key: token.to_string(),
            account: subscription
                .external_account_identifiers
                .and_then(|id| id.obfuscated_external_account_id),
            family_app_transaction: None,
            sku,
            ownership: Ownership::Purchased,
            starts,
            expires,
            observed: now,
            revoked: !active,
        },
    })
}

impl Play {
    pub(crate) async fn verify(&self, token: &str, now: DateTime<Utc>) -> Result<VerifiedPlay> {
        verify(self, token, now, self.sandbox).await
    }
}

#[cfg(test)]
#[path = "play_tests.rs"]
mod tests;
