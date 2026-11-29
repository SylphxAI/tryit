use serde_json::json;

use super::super::checkout::{safe_return_to, session_body, Consent};
use super::super::Money;
use super::{catalog_fixture, fake_money, parsed, USER};

#[tokio::test]
async fn checkout_only_sends_allowed_money_metadata() {
    use super::super::checkout_attribution::CheckoutAttribution;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    let (money, fake) =
        fake_money(200, json!({"decision": "not_entitled", "entitled": false})).await;
    let catalog = parsed(catalog_fixture(&[]));
    let consent = Consent::for_plan(false, false).unwrap();
    let full = "granted,granted,granted,granted";
    let analytics = "granted,denied,denied,denied";
    for (snapshot, gpc, duplicate) in [
        (Some(full), false, false),
        (Some(analytics), false, false),
        (Some("denied,denied,denied,denied"), false, false),
        (None, false, false),
        (Some(full), true, false),
        (Some(full), false, true),
        (Some("denied,granted,granted,granted"), false, false),
    ] {
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(
            "x-puzzled-entry-surface",
            "seo_vs-nyt-games".parse().unwrap(),
        );
        headers.insert(
            "cookie",
            "puzzled_attr=s%3Dlegacy%26g%3Dlegacy; _ga=GA1.1.88.99"
                .parse()
                .unwrap(),
        );
        headers.insert(
            "referer",
            "https://tryit.fun/private?secret=never-forwarded"
                .parse()
                .unwrap(),
        );
        let fields = json!({"ga_client_id":"12345.67890", "ga_session_id":"1234567890", "gclid":"test_g", "gbraid":"test_gb", "wbraid":"test_wb", "fbc":"fb.1.1234567890.test_fb", "fbp":"fb.1.1234567890.111", "utm_source":"google", "utm_id":"campaign-2", "utm_term":"private@example.test", "unknown":"never-forwarded"});
        headers.insert(
            "x-puzzled-signal-attribution",
            URL_SAFE_NO_PAD.encode(fields.to_string()).parse().unwrap(),
        );
        if let Some(snapshot) = snapshot {
            headers.insert("x-puzzled-signal-consent", snapshot.parse().unwrap());
        }
        if duplicate {
            headers.append("x-puzzled-signal-consent", full.parse().unwrap());
        }
        if gpc {
            headers.insert("sec-gpc", "0, 1".parse().unwrap());
        }
        let measurement = CheckoutAttribution::from_headers(&headers);
        let stored = puzzled_core::attribution::Attribution::from_cookie("s=stored&g=stored_ad");
        let tags = measurement.money_tags(stored);
        let result = super::super::checkout::create_guest_session(
            &money,
            &catalog,
            "individual_monthly",
            "en-US",
            "USD",
            tags.as_ref(),
            None,
            consent,
            measurement,
            None,
        )
        .await
        .unwrap();
        assert_eq!(result.created.url, "https://checkout.example/pay/cs_1");
    }
    fake.lock().unwrap().reject_checkout = true;
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("x-puzzled-signal-consent", full.parse().unwrap());
    assert!(super::super::checkout::create_guest_session(
        &money,
        &catalog,
        "individual_monthly",
        "en-US",
        "USD",
        None,
        None,
        consent,
        super::super::checkout_attribution::CheckoutAttribution::from_headers(&headers),
        None,
    )
    .await
    .is_err());
    let fake = fake.lock().unwrap();
    let dims = |i: usize| &fake.sessions[i]["metadata"];
    assert_eq!(dims(0)["entry_surface"], "seo_vs-nyt-games");
    assert_eq!(dims(0)["utm_source"], "stored");
    assert_eq!(dims(0)["gclid"], "test_g");
    assert_eq!(dims(1)["utm_source"], "stored");
    assert!(dims(1).get("gclid").is_none());
    for index in 2..7 {
        assert!(dims(index).get("entry_surface").is_none());
        assert!(dims(index).get("gclid").is_none());
        assert!(dims(index).get("utm_source").is_none());
    }
    assert!(!fake
        .sessions
        .iter()
        .any(|body| body.to_string().contains("12345.67890")));
    assert!(!fake
        .sessions
        .iter()
        .any(|body| body.to_string().contains("test_fb")));
}

#[test]
fn session_body_carries_the_click_id_in_metadata() {
    let money = Money::new("http://x/env", "k", "https://puzzled.test/");
    let tags = puzzled_core::attribution::Attribution {
        gclid: Some("Cj0KCQ_abc-1".into()),
        ..Default::default()
    };
    let body = session_body(
        &money,
        USER,
        "individual_monthly",
        "k_solo_m",
        "",
        None,
        Some(&tags),
        None,
        Consent::RecurringSubscription,
    );
    assert_eq!(body["metadata"]["gclid"], "Cj0KCQ_abc-1");
    assert!(body.get("client_reference_id").is_none());
    let none = session_body(
        &money,
        USER,
        "individual_monthly",
        "k_solo_m",
        "",
        None,
        None,
        None,
        Consent::RecurringSubscription,
    );
    assert!(none["metadata"].get("gclid").is_none());
}

#[test]
fn session_body_carries_attribution() {
    let money = Money::new("http://x/env", "k", "https://puzzled.test/");
    let tags = puzzled_core::attribution::Attribution {
        source: Some("tryit".into()),
        referral: Some("res_1".into()),
        ..Default::default()
    };
    let body = session_body(
        &money,
        USER,
        "individual_monthly",
        "k_solo_m",
        "",
        None,
        Some(&tags),
        Some("/games/sudoku?mode=archive&date=2026-11-10"),
        Consent::RecurringSubscription,
    );
    assert_eq!(body["metadata"]["utm_source"], "tryit");
    assert_eq!(body["metadata"]["ref"], "res_1");
    assert_eq!(
        body["success_url"],
        "https://puzzled.test/settings/subscription?checkout=success&s={CHECKOUT_SESSION_ID}&callbackUrl=%2Fgames%2Fsudoku%3Fmode%3Darchive%26date%3D2026-11-10"
    );
    assert_eq!(
        body["cancel_url"],
        "https://puzzled.test/pricing?checkout=cancelled&callbackUrl=%2Fgames%2Fsudoku%3Fmode%3Darchive%26date%3D2026-11-10"
    );
    assert_eq!(safe_return_to("//evil.example"), None);
    assert_eq!(safe_return_to("https://evil.example/a"), None);
    assert_eq!(
        safe_return_to("/games/sudoku").as_deref(),
        Some("/games/sudoku")
    );
}
