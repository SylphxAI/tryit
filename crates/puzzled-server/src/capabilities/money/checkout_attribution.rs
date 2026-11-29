//! Consent-gated checkout metadata for Money. The SDK owns the Events binding.
use axum::http::HeaderMap;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use puzzled_core::attribution::{clean_value, click_id, Attribution};
use serde_json::Value;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Consent {
    #[default]
    Denied,
    AnalyticsOnly,
    Granted,
}

#[derive(Default)]
pub(crate) struct CheckoutAttribution<'a> {
    consent: Consent,
    pub(super) entry_surface: Option<&'a str>,
    fields: Value,
}

// Order on the wire: analytics_storage, ad_storage, ad_user_data, ad_personalization.
impl<'a> CheckoutAttribution<'a> {
    pub(crate) fn from_headers(headers: &'a HeaderMap) -> Self {
        if gpc(headers) {
            return Self::default();
        }
        let consent = match single_header(headers, "x-puzzled-signal-consent") {
            Some("granted,granted,granted,granted") => Consent::Granted,
            Some("granted,denied,denied,denied") => Consent::AnalyticsOnly,
            _ => Consent::Denied,
        };
        if consent == Consent::Denied {
            return Self::default();
        }
        let fields = single_header(headers, "x-puzzled-signal-attribution")
            .filter(|value| value.len() <= 6144)
            .and_then(|value| URL_SAFE_NO_PAD.decode(value).ok())
            .and_then(|json| serde_json::from_slice(&json).ok())
            .unwrap_or_default();
        Self {
            consent,
            entry_surface: single_header(headers, "x-puzzled-entry-surface")
                .filter(|value| allowed_surface(value)),
            fields,
        }
    }

    pub(crate) fn analytics_granted(&self) -> bool {
        self.consent != Consent::Denied
    }

    fn field(&self, name: &str) -> Option<&str> {
        self.fields.get(name)?.as_str()
    }

    pub(crate) fn money_tags(&self, stored: Option<Attribution>) -> Option<Attribution> {
        if !self.analytics_granted() {
            return None;
        }
        let mut tags = stored.unwrap_or_else(|| {
            let utm = |name| self.field(name).and_then(clean_value);
            Attribution {
                source: utm("utm_source"),
                medium: utm("utm_medium"),
                campaign: utm("utm_campaign"),
                term: utm("utm_term"),
                content: utm("utm_content"),
                ..Default::default()
            }
        });
        let current_click = |name| {
            (self.consent == Consent::Granted)
                .then(|| self.field(name).and_then(click_id))
                .flatten()
        };
        tags.gclid = current_click("gclid");
        tags.gbraid = current_click("gbraid");
        tags.wbraid = current_click("wbraid");
        tags.fbclid = None;
        (tags.has_tag() || tags.has_click_id()).then_some(tags)
    }
}

pub(crate) fn gpc(headers: &HeaderMap) -> bool {
    let mut values = headers.get_all("sec-gpc").iter();
    values
        .next()
        .is_some_and(|value| value.as_bytes() != b"0" || values.next().is_some())
}

fn single_header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

fn token(value: &str, max_bytes: usize) -> bool {
    !value.is_empty()
        && value.len() <= max_bytes
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn allowed_surface(value: &str) -> bool {
    token(value, 100)
        && matches!(
            value,
            "pricing_subscribe"
                | "pricing_card"
                | "pricing_family_card"
                | "game_unlock"
                | "game_unlock_archive"
                | "practice_upsell"
                | "archive_banner"
                | "result_card"
                | "result_card_picks_exhausted"
                | "stats_banner"
                | "milestone_prompt"
                | "picks_pill"
                | "seo_vs-nyt-games"
                | "seo_vs-lumosity"
                | "seo_vs-linkedin-games"
                | "seo_vs-elevate"
                | "seo_vs-puzzmo"
                | "seo_vs-brilliant"
                | "seo_vs-wordle"
                | "seo_vs-hub"
                | "seo_daily-word-and-logic-puzzles-online"
                | "seo_family-brain-games-no-ads"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_surface_enum_drops_even_token_shaped_private_values() {
        for value in [
            "pricing_card",
            "seo_vs-nyt-games",
            "stats_banner",
            "practice_upsell",
        ] {
            assert!(allowed_surface(value));
        }
        for value in [
            "seo_vs-5551234",
            "pricing_card?query=value",
            "private_person",
            "user@example.test",
            " pricing_card",
            "prícing_card",
            &"a".repeat(101),
        ] {
            assert!(!allowed_surface(value));
        }
    }
}
