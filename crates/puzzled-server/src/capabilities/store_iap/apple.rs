//! App Store Server API JWS authority. The signing key comes from the leaf
//! that OpenSSL verifies back to the Apple G3 trust anchor, never from a
//! caller-provided root, a JWT jwk, or a key URL.
use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::{DateTime, Utc};
use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
use openssl::{
    nid::Nid,
    stack::Stack,
    x509::{store::X509StoreBuilder, verify::X509VerifyParam, X509StoreContext, X509},
};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;
use x509_parser::prelude::{FromDer, X509Certificate};

use super::{from_ms, pass_end, Ownership, Purchase, Result, Sku, StoreError, APP_ID};
const LEAF_POLICY: &str = "1.2.840.113635.100.6.11.1";
const INTERMEDIATE_POLICY: &str = "1.2.840.113635.100.6.2.1";
const ROOT_DER: &[u8] = include_bytes!("apple-root-g3.cer");

#[derive(Clone)]
pub(crate) struct Apple {
    root: X509,
    app_id: u64,
    environment: &'static str,
}

impl Apple {
    pub(crate) fn from_settings(read: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let app_id = read("TRYIT_APPLE_APP_ID")?
            .trim()
            .parse::<u64>()
            .ok()
            .filter(|id| *id != 0)?;
        let environment = match read("TRYIT_APPLE_IAP_ENVIRONMENT").as_deref() {
            None | Some("Production") => "Production",
            Some("Sandbox") => "Sandbox",
            _ => return None,
        };
        Some(Self {
            root: X509::from_der(ROOT_DER).ok()?,
            app_id,
            environment,
        })
    }

    fn signed(&self, jws: &str, now: DateTime<Utc>) -> Result<Value> {
        fn invalid<T>(_: T) -> StoreError {
            StoreError::Invalid
        }
        if jws.len() > 32768 {
            return Err(StoreError::Invalid);
        }
        // External protocol boundary: App Store Server JWS is ES256 (P-256)
        // with an x5c chain to Apple Root CA G3; the algorithm is Apple's.
        let hdr = decode_header(jws).map_err(invalid)?;
        let Some(chain) = hdr
            .x5c
            .filter(|chain| chain.len() == 3 && hdr.alg == Algorithm::ES256)
        else {
            return Err(StoreError::Invalid);
        };
        let certs = chain
            .into_iter()
            .map(|cert| STANDARD.decode(cert).map_err(invalid))
            .collect::<Result<Vec<_>>>()?;
        if certs[2] != self.root.to_der().map_err(invalid)?
            || !has_policy(&certs[0], LEAF_POLICY)
            || !has_policy(&certs[1], INTERMEDIATE_POLICY)
        {
            return Err(StoreError::Invalid);
        }
        let leaf = X509::from_der(&certs[0]).map_err(invalid)?;
        let leaf_key = leaf.public_key().map_err(invalid)?;
        if leaf_key.ec_key().map_err(invalid)?.group().curve_name() != Some(Nid::X9_62_PRIME256V1) {
            return Err(StoreError::Invalid);
        }
        let leaf_key = DecodingKey::from_ec_pem(&leaf_key.public_key_to_pem().map_err(invalid)?)
            .map_err(invalid)?;
        let mut validation = Validation::new(Algorithm::ES256);
        validation.required_spec_claims.clear();
        validation.validate_exp = false; // Apple signs signedDate, not JWT exp.
        let data = decode::<Value>(jws, &leaf_key, &validation)
            .map_err(invalid)?
            .claims;
        let signed = from_ms(
            data["signedDate"]
                .as_i64()
                .or_else(|| data["receiptCreationDate"].as_i64())
                .ok_or(StoreError::Invalid)?,
        )?;
        if signed.timestamp() > now.timestamp() + 60 {
            return Err(StoreError::Invalid);
        }
        let mut parameter = X509VerifyParam::new().map_err(invalid)?;
        parameter.set_time(signed.timestamp());
        parameter.set_depth(2);
        let mut store = X509StoreBuilder::new().map_err(invalid)?;
        store.add_cert(self.root.clone()).map_err(invalid)?;
        store.set_param(&parameter).map_err(invalid)?;
        let mut intermediates = Stack::new().map_err(invalid)?;
        intermediates
            .push(X509::from_der(&certs[1]).map_err(invalid)?)
            .map_err(invalid)?;
        let mut context = X509StoreContext::new().map_err(invalid)?;
        if !context
            .init(&store.build(), &leaf, &intermediates, |ctx| {
                ctx.verify_cert()
            })
            .map_err(invalid)?
        {
            return Err(StoreError::Invalid);
        }
        Ok(data)
    }

    pub(crate) fn family_proof(
        &self,
        jws: &str,
        purchase: &Purchase,
        now: DateTime<Utc>,
    ) -> Result<()> {
        let app = self.signed(jws, now)?;
        if app["bundleId"].as_str() != Some(APP_ID)
            || app["environment"].as_str() != Some(self.environment)
            || (self.environment == "Production" && app["appAppleId"].as_u64() != Some(self.app_id))
            || app["appTransactionId"].as_str().filter(|id| !id.is_empty())
                != purchase.family_app_transaction.as_deref()
            || purchase.family_app_transaction.is_none()
        {
            return Err(StoreError::Invalid);
        }
        Ok(())
    }

    pub(crate) fn transaction(&self, jws: &str, now: DateTime<Utc>) -> Result<Purchase> {
        let tx: Transaction =
            serde_json::from_value(self.signed(jws, now)?).map_err(|_| StoreError::Invalid)?;
        let sku = Sku::parse(&tx.product_id).ok_or(StoreError::Invalid)?;
        if tx.bundle_id != APP_ID
            || tx.environment != self.environment
            || tx.transaction_id.is_empty()
            || tx.quantity != 1
        {
            return Err(StoreError::Invalid);
        }
        let ownership = match tx.in_app_ownership_type.as_str() {
            "PURCHASED" => Ownership::Purchased,
            "FAMILY_SHARED" if sku.family() => Ownership::FamilyShared,
            _ => return Err(StoreError::Invalid),
        };
        let (starts, expires) = match tx.kind.as_str() {
            "Non-Renewing Subscription" if sku == Sku::Pass => {
                (from_ms(tx.purchase_date)?, pass_end(tx.purchase_date)?)
            }
            "Auto-Renewable Subscription" if sku != Sku::Pass => (
                from_ms(tx.purchase_date)?,
                from_ms(tx.expires_date.ok_or(StoreError::Invalid)?)?,
            ),
            _ => return Err(StoreError::Invalid),
        };
        if starts >= expires || tx.purchase_date > tx.signed_date {
            return Err(StoreError::Invalid);
        }
        Ok(Purchase {
            provider: if self.environment == "Production" {
                "apple"
            } else {
                "apple_sandbox"
            },
            receipt_key: tx.transaction_id,
            // A Family recipient has their own transaction and can never inherit
            // the purchaser's app account binding or the right to invite seats.
            account: if ownership == Ownership::Purchased {
                tx.app_account_token
            } else {
                None
            },
            family_app_transaction: tx.app_transaction_id,
            sku,
            ownership,
            starts,
            expires,
            observed: from_ms(tx.signed_date)?,
            revoked: tx.revocation_date.is_some() || tx.is_upgraded.unwrap_or(false),
        })
    }

    pub(crate) fn notification(&self, jws: &str, now: DateTime<Utc>) -> Result<Option<Purchase>> {
        let outer = self.signed(jws, now)?;
        let kind = outer["notificationType"]
            .as_str()
            .ok_or(StoreError::Invalid)?;
        if kind == "TEST" {
            return Ok(None);
        }
        let data = &outer["data"];
        if data["bundleId"].as_str() != Some(APP_ID)
            || data["environment"].as_str() != Some(self.environment)
            || (self.environment == "Production"
                && data["appAppleId"].as_u64() != Some(self.app_id))
        {
            return Err(StoreError::Invalid);
        }
        let Some(jws) = data["signedTransactionInfo"].as_str() else {
            return Ok(None);
        };
        let mut purchase = self.transaction(jws, now)?;
        let observed = from_ms(outer["signedDate"].as_i64().ok_or(StoreError::Invalid)?)?;
        // A later notification can assert revocation even when the nested
        // transaction is unchanged. Stale notifications cannot resurrect it.
        if matches!(kind, "REFUND" | "REVOKE") {
            purchase.revoked = true;
        }
        if kind == "REFUND_REVERSED" {
            purchase.revoked = false;
        }
        purchase.observed = purchase.observed.max(observed);
        Ok(Some(purchase))
    }
}

fn has_policy(der: &[u8], oid: &str) -> bool {
    X509Certificate::from_der(der).is_ok_and(|(rest, cert)| {
        rest.is_empty()
            && cert
                .extensions()
                .iter()
                .any(|extension| extension.oid.to_id_string() == oid)
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Transaction {
    bundle_id: String,
    environment: String,
    transaction_id: String,
    product_id: String,
    #[serde(rename = "type")]
    kind: String,
    in_app_ownership_type: String,
    app_account_token: Option<Uuid>,
    app_transaction_id: Option<String>,
    purchase_date: i64,
    expires_date: Option<i64>,
    signed_date: i64,
    revocation_date: Option<i64>,
    is_upgraded: Option<bool>,
    quantity: u32,
}

#[cfg(test)]
#[path = "apple_tests.rs"]
mod tests;
