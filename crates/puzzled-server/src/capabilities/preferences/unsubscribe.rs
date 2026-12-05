//! Sign and verify `userId.base36Milliseconds.signature` email links.
//! The signature is the full 256-bit HMAC-SHA256 tag as unpadded base64url.
//! The dedicated key grants only marketing opt-out, never authenticated settings.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use uuid::Uuid;

const EXPIRY_MS: i64 = 30 * 24 * 60 * 60 * 1_000;
const CLOCK_SKEW_MS: i64 = 5 * 60 * 1_000;
/// Unpadded base64url length of a 32-byte HMAC-SHA256 tag.
const TAG_B64_LEN: usize = 43;
/// Links mailed before the 256-bit cut carried the first 8 tag bytes as hex.
/// They are honoured only if issued before this instant, so no fresh 64-bit
/// forgery can verify; every such link expires by 2027-01-05T00:00Z, after
/// which this branch is dead and must be deleted (DM #85 / HQ #848).
const LEGACY_HEX_LEN: usize = 16;
const LEGACY_ISSUED_BEFORE_MS: i64 = 1_796_515_200_000; // 2026-12-06T00:00:00Z

#[derive(Clone)]
pub struct UnsubscribeTokens {
    secret: String,
}

impl UnsubscribeTokens {
    pub fn new(secret: String) -> Self {
        Self { secret }
    }

    pub fn from_env() -> Option<Self> {
        std::env::var("EMAIL_UNSUBSCRIBE_SECRET")
            .ok()
            .filter(|secret| !secret.is_empty())
            .map(Self::new)
    }

    fn mac(&self, payload: &str) -> Option<Hmac<Sha256>> {
        let mut mac = Hmac::<Sha256>::new_from_slice(self.secret.as_bytes()).ok()?;
        mac.update(payload.as_bytes());
        Some(mac)
    }

    pub fn sign(&self, user_id: Uuid, now_ms: i64) -> Result<String, String> {
        let mut remaining =
            u64::try_from(now_ms).map_err(|_| "invalid_unsubscribe_timestamp".to_string())?;
        let mut digits = Vec::new();
        loop {
            digits.push(char::from(
                b"0123456789abcdefghijklmnopqrstuvwxyz"[(remaining % 36) as usize],
            ));
            remaining /= 36;
            if remaining == 0 {
                break;
            }
        }
        let timestamp: String = digits.into_iter().rev().collect();
        let payload = format!("{user_id}.{timestamp}");
        let tag = self
            .mac(&payload)
            .ok_or_else(|| "invalid_unsubscribe_key".to_string())?
            .finalize()
            .into_bytes();
        Ok(format!("{payload}.{}", URL_SAFE_NO_PAD.encode(tag)))
    }

    pub fn verify(&self, token: &str, now_ms: i64) -> Option<Uuid> {
        let mut parts = token.split('.');
        let user = parts.next()?;
        let timestamp = parts.next()?;
        let signature = parts.next()?;
        if parts.next().is_some()
            || timestamp.is_empty()
            || !timestamp
                .bytes()
                .all(|c| c.is_ascii_digit() || c.is_ascii_lowercase())
        {
            return None;
        }
        let user_id = Uuid::parse_str(user).ok()?;
        let issued_ms = i64::from_str_radix(timestamp, 36).ok()?;
        if issued_ms < now_ms.checked_sub(EXPIRY_MS)?
            || issued_ms > now_ms.checked_add(CLOCK_SKEW_MS)?
        {
            return None;
        }
        let mac = self.mac(&format!("{user}.{timestamp}"))?;
        match signature.len() {
            TAG_B64_LEN => {
                let provided = URL_SAFE_NO_PAD.decode(signature).ok()?;
                // Reject non-canonical encodings so each tag has one spelling.
                if URL_SAFE_NO_PAD.encode(&provided) != signature {
                    return None;
                }
                mac.verify_slice(&provided).ok()?;
            }
            LEGACY_HEX_LEN if issued_ms < LEGACY_ISSUED_BEFORE_MS => {
                if !signature.bytes().all(|c| c.is_ascii_hexdigit()) {
                    return None;
                }
                let mut provided = [0_u8; 8];
                for (i, byte) in provided.iter_mut().enumerate() {
                    *byte = u8::from_str_radix(&signature[i * 2..i * 2 + 2], 16).ok()?;
                }
                // Constant-time compare of the left-truncated legacy tag.
                mac.verify_truncated_left(&provided).ok()?;
            }
            _ => return None,
        }
        Some(user_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Full HMAC-SHA256('test-unsubscribe-key', payload) as unpadded base64url.
    const TOKEN: &str =
        "00000000-0000-0000-0000-000000000001.loyw3v28.zpXXhGmMqtUKVzG-RcOYA52BmqhZu0wSYTbrgigwjjY";
    // Pre-cut link for the same payload: first 8 tag bytes as hex.
    const LEGACY: &str = "00000000-0000-0000-0000-000000000001.loyw3v28.ce95d784698caad5";
    const ISSUED: i64 = 1_700_000_000_000;

    fn legacy_link(tokens: &UnsubscribeTokens, user: Uuid, issued_ms: i64) -> Option<String> {
        let full = tokens.sign(user, issued_ms).ok()?;
        let payload = full.rsplit_once('.')?.0.to_string();
        let tag = tokens.mac(&payload)?.finalize().into_bytes();
        let hex: String = tag[..8].iter().map(|b| format!("{b:02x}")).collect();
        Some(format!("{payload}.{hex}"))
    }

    #[test]
    fn signs_full_256_bit_links() -> Result<(), String> {
        let tokens = UnsubscribeTokens::new("test-unsubscribe-key".into());
        let user = Uuid::from_u128(1);
        let token = tokens.sign(user, ISSUED)?;
        assert_eq!(token, TOKEN);
        let tag = token.rsplit('.').next().ok_or("missing tag")?;
        assert_eq!(tag.len(), TAG_B64_LEN);
        let raw = URL_SAFE_NO_PAD.decode(tag).map_err(|e| e.to_string())?;
        assert_eq!(raw.len(), 32);
        assert_eq!(tokens.verify(&token, ISSUED), Some(user));
        Ok(())
    }

    #[test]
    fn signs_at_unix_epoch_but_rejects_negative_timestamps() -> Result<(), String> {
        let tokens = UnsubscribeTokens::new("test-unsubscribe-key".into());
        let user = Uuid::from_u128(1);
        let token = tokens.sign(user, 0)?;
        assert_eq!(token.split('.').nth(1), Some("0"));
        assert_eq!(tokens.verify(&token, 0), Some(user));
        assert_eq!(
            tokens.sign(user, -1),
            Err("invalid_unsubscribe_timestamp".into())
        );
        Ok(())
    }

    #[test]
    fn accepts_links_at_expiry_boundary() {
        let verifier = UnsubscribeTokens::new("test-unsubscribe-key".into());
        for token in [TOKEN, LEGACY] {
            assert!(verifier.verify(token, ISSUED).is_some());
            assert!(verifier.verify(token, ISSUED + EXPIRY_MS).is_some());
            assert!(verifier.verify(token, ISSUED - CLOCK_SKEW_MS).is_some());
        }
    }

    #[test]
    fn honours_already_mailed_legacy_links_only_before_the_cut() {
        let verifier = UnsubscribeTokens::new("test-unsubscribe-key".into());
        let user = Uuid::from_u128(7);
        let before = LEGACY_ISSUED_BEFORE_MS - 1;
        let mailed = legacy_link(&verifier, user, before).unwrap_or_default();
        assert_eq!(verifier.verify(&mailed, before + EXPIRY_MS), Some(user));
        assert!(verifier.verify(&mailed, before + EXPIRY_MS + 1).is_none());
        // A 64-bit tag minted at or after the cut never verifies.
        let at = LEGACY_ISSUED_BEFORE_MS;
        let forged = legacy_link(&verifier, user, at).unwrap_or_default();
        assert_eq!(
            forged.rsplit('.').next().map(str::len),
            Some(LEGACY_HEX_LEN)
        );
        assert!(verifier.verify(&forged, at).is_none());
        // Full tags keep working after the cut.
        let fresh = verifier.sign(user, at).unwrap_or_default();
        assert_eq!(verifier.verify(&fresh, at), Some(user));
    }

    #[test]
    fn rejects_forged_expired_future_truncated_and_malformed_links() {
        let verifier = UnsubscribeTokens::new("test-unsubscribe-key".into());
        for token in [TOKEN, LEGACY] {
            assert!(verifier.verify(token, ISSUED + EXPIRY_MS + 1).is_none());
            assert!(verifier.verify(token, ISSUED - CLOCK_SKEW_MS - 1).is_none());
            assert!(verifier
                .verify(&token.replace("000001.", "000002."), ISSUED)
                .is_none());
            assert!(UnsubscribeTokens::new("wrong-key".into())
                .verify(token, ISSUED)
                .is_none());
        }
        let (payload, tag) = TOKEN.rsplit_once('.').unwrap_or_default();
        // Any tag length other than full base64url or legacy hex is refused,
        // including truncations of a valid full tag.
        for cut in [8, 16, 22, 32, 42] {
            assert!(verifier
                .verify(&format!("{payload}.{}", &tag[..cut]), ISSUED)
                .is_none());
        }
        // Padded, standard-alphabet, and non-canonical trailing-bit spellings.
        let mut flipped = tag.to_string();
        flipped.pop();
        flipped.push('Z');
        for bad in [
            format!("{tag}="),
            tag.replace('-', "+"),
            flipped,
            "A".repeat(TAG_B64_LEN),
        ] {
            assert!(verifier
                .verify(&format!("{payload}.{bad}"), ISSUED)
                .is_none());
        }
        for token in [
            "",
            "user.signature",
            "user.invalid.signature",
            "user.0.0000000000000000",
            "user.zzzzzzzzzzzzzzzzzzzz.0000000000000000",
        ] {
            assert!(verifier.verify(token, ISSUED).is_none());
        }
    }
}
