#![allow(clippy::unwrap_used)]

use super::*;
use jsonwebtoken::{encode, EncodingKey, Header};
use openssl::{
    asn1::{Asn1Integer, Asn1Time},
    bn::BigNum,
    ec::{EcGroup, EcKey},
    hash::MessageDigest,
    pkey::{PKey, Private},
    x509::{
        extension::{BasicConstraints, KeyUsage},
        X509Extension, X509Name,
    },
};
use serde_json::json;

struct Chain {
    verifier: Apple,
    signing: EncodingKey,
    header: Header,
}

fn cert(serial: u32, kind: &str, parent: Option<(&X509, &PKey<Private>)>) -> (X509, PKey<Private>) {
    let group = EcGroup::from_curve_name(Nid::X9_62_PRIME256V1).unwrap();
    let key = PKey::from_ec_key(EcKey::generate(&group).unwrap()).unwrap();
    let mut name = X509Name::builder().unwrap();
    name.append_entry_by_text("CN", kind).unwrap();
    let name = name.build();
    let mut cert = X509::builder().unwrap();
    cert.set_version(2).unwrap();
    cert.set_serial_number(&Asn1Integer::from_bn(&BigNum::from_u32(serial).unwrap()).unwrap())
        .unwrap();
    cert.set_subject_name(&name).unwrap();
    cert.set_issuer_name(parent.map_or(&*name, |(cert, _)| cert.subject_name()))
        .unwrap();
    cert.set_not_before(&Asn1Time::from_unix(1_750_000_000).unwrap())
        .unwrap();
    cert.set_not_after(&Asn1Time::from_unix(1_900_000_000).unwrap())
        .unwrap();
    cert.set_pubkey(&key).unwrap();
    let mut constraints = BasicConstraints::new();
    let mut usage = KeyUsage::new();
    if kind != "leaf" {
        constraints.ca();
        usage.key_cert_sign().crl_sign();
    } else {
        usage.digital_signature();
    }
    cert.append_extension(constraints.critical().build().unwrap())
        .unwrap();
    cert.append_extension(usage.critical().build().unwrap())
        .unwrap();
    if let Some(oid) = match kind {
        "leaf" => Some(LEAF_POLICY),
        "intermediate" => Some(INTERMEDIATE_POLICY),
        _ => None,
    } {
        let oid = openssl::asn1::Asn1Object::from_str(oid).unwrap();
        let value = openssl::asn1::Asn1OctetString::new_from_bytes(&[5, 0]).unwrap();
        cert.append_extension(X509Extension::new_from_der(&oid, false, &value).unwrap())
            .unwrap();
    }
    cert.sign(parent.map_or(&key, |(_, key)| key), MessageDigest::sha256())
        .unwrap();
    (cert.build(), key)
}

fn chain() -> Chain {
    let (root, root_key) = cert(1, "root", None);
    let (intermediate, intermediate_key) = cert(2, "intermediate", Some((&root, &root_key)));
    let (leaf, key) = cert(3, "leaf", Some((&intermediate, &intermediate_key)));
    let mut header = Header::new(Algorithm::ES256);
    header.x5c = Some(
        [leaf, intermediate, root.clone()]
            .iter()
            .map(|cert| STANDARD.encode(cert.to_der().unwrap()))
            .collect(),
    );
    Chain {
        verifier: Apple {
            root,
            app_id: 123,
            environment: "Production",
        },
        signing: EncodingKey::from_ec_pem(&key.private_key_to_pem_pkcs8().unwrap()).unwrap(),
        header,
    }
}

impl Chain {
    fn sign(&self, value: &Value) -> String {
        encode(&self.header, value, &self.signing).unwrap()
    }
}
const NOW_MS: i64 = 1_800_000_000_000;

fn transaction(sku: &str, ownership: &str) -> Value {
    json!({"signedDate": NOW_MS, "purchaseDate": NOW_MS-6000, "expiresDate": NOW_MS+86_400_000,
        "transactionId": "store-1", "bundleId": APP_ID, "environment": "Production", "quantity": 1,
        "type": if sku == "tryit_3day_pass" {"Non-Renewing Subscription"} else {"Auto-Renewable Subscription"},
        "productId": sku, "inAppOwnershipType": ownership, "appTransactionId": "family-member-1"})
}

#[test]
fn signed_chain_family_classifier_and_exact_pass_window() {
    let chain = chain();
    let now = from_ms(NOW_MS).unwrap();
    let family = chain.sign(&transaction("tryit_family_monthly", "FAMILY_SHARED"));
    let family = chain.verifier.transaction(&family, now).unwrap();
    assert_eq!(family.ownership, Ownership::FamilyShared);
    let app = chain.sign(
        &json!({"receiptCreationDate": NOW_MS, "appAppleId": 123, "bundleId": APP_ID,
        "environment": "Production", "appTransactionId": "family-member-1"}),
    );
    assert_eq!(chain.verifier.family_proof(&app, &family, now), Ok(()));
    let wrong = chain.sign(
        &json!({"receiptCreationDate": NOW_MS, "appAppleId": 123, "bundleId": APP_ID,
        "environment": "Production", "appTransactionId": "different-member"}),
    );
    assert_eq!(
        chain.verifier.family_proof(&wrong, &family, now),
        Err(StoreError::Invalid)
    );
    for sku in ["tryit_plus_monthly", "tryit_plus_annual", "tryit_3day_pass"] {
        let proof = chain.sign(&transaction(sku, "FAMILY_SHARED"));
        assert_eq!(
            chain.verifier.transaction(&proof, now).err(),
            Some(StoreError::Invalid)
        );
    }
    let pass = chain.sign(&transaction("tryit_3day_pass", "PURCHASED"));
    let pass = chain.verifier.transaction(&pass, now).unwrap();
    assert_eq!(
        pass.expires.signed_duration_since(pass.starts).num_hours(),
        72
    );
}

#[test]
fn refuses_forged_signature_foreign_root_app_and_environment() {
    let trusted = chain();
    let other = chain();
    let now = from_ms(NOW_MS).unwrap();
    let mut tx = transaction("tryit_plus_monthly", "PURCHASED");
    assert!(trusted.verifier.transaction(&other.sign(&tx), now).is_err());
    let forged = encode(&trusted.header, &tx, &other.signing).unwrap();
    assert!(trusted.verifier.transaction(&forged, now).is_err());
    tx["environment"] = json!("Sandbox");
    assert!(trusted
        .verifier
        .transaction(&trusted.sign(&tx), now)
        .is_err());
    tx["environment"] = json!("Production");
    tx["bundleId"] = json!("other.app");
    assert!(trusted
        .verifier
        .transaction(&trusted.sign(&tx), now)
        .is_err());
}

#[test]
fn v2_envelope_and_transaction_both_verify_before_revocation() {
    let chain = chain();
    let now = from_ms(NOW_MS).unwrap();
    let tx = chain.sign(&transaction("tryit_family_annual", "FAMILY_SHARED"));
    let mut v2 = json!({"notificationType": "REVOKE", "signedDate": NOW_MS, "data": {
        "signedTransactionInfo": tx, "bundleId": APP_ID, "environment": "Production", "appAppleId": 123
    }});
    let purchase = chain
        .verifier
        .notification(&chain.sign(&v2), now)
        .unwrap()
        .unwrap();
    assert!(purchase.revoked);
    v2["data"]["appAppleId"] = json!(456);
    assert!(chain.verifier.notification(&chain.sign(&v2), now).is_err());
}

#[tokio::test]
async fn family_lifecycle_preserves_one_recipient_across_signed_renewals() {
    use super::super::{active, record};
    use crate::test_support::fresh_database;
    let Some(pool) = fresh_database().await else {
        return;
    };
    let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
    for id in [a, b] {
        sqlx::query("INSERT INTO auth_subjects (user_id,subject) VALUES ($1,$2)")
            .bind(id)
            .bind(format!("principal-{id}"))
            .execute(&pool)
            .await
            .unwrap();
    }
    let chain = chain();
    let now = from_ms(NOW_MS).unwrap();
    let mut payload = transaction("tryit_family_monthly", "FAMILY_SHARED");
    let first = chain
        .verifier
        .transaction(&chain.sign(&payload), now)
        .unwrap();
    record(&pool, &first, Some(a), true, None).await.unwrap();
    assert!(active(&pool, &a.to_string(), false, now).await.unwrap());
    assert!(!active(&pool, &a.to_string(), true, now).await.unwrap());
    payload["transactionId"] = json!("store-renewal");
    payload["expiresDate"] = json!(NOW_MS + 2 * 86_400_000);
    let renewal = chain
        .verifier
        .transaction(&chain.sign(&payload), now)
        .unwrap();
    assert_eq!(
        record(&pool, &renewal, Some(b), true, None).await,
        Err(StoreError::Conflict)
    );
    record(&pool, &renewal, None, false, None).await.unwrap();
    assert!(active(&pool, &a.to_string(), false, first.expires)
        .await
        .unwrap());
    record(&pool, &renewal, None, false, None).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM store_purchases WHERE user_id = $1")
            .bind(a)
            .fetch_one(&pool)
            .await
            .unwrap(),
        2
    );
}
