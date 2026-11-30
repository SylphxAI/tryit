use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::json;
use tower::ServiceExt;

use super::super::client::Catalog;
use super::super::pricing::{checkout_plan, plans};
use super::{catalog_fixture, fake_money, fake_money_router, parsed};

#[tokio::test]
async fn catalogue_fixture_refuses_legacy_collection() {
    let (_, fake) = fake_money(200, json!({})).await;
    let app = fake_money_router(fake);
    for (path, expected) in [
        (
            "/v1/orgs/o/projects/p/envs/e/price_catalogs/default",
            StatusCode::OK,
        ),
        (
            "/v1/orgs/o/projects/p/envs/e/catalogs/default",
            StatusCode::NOT_FOUND,
        ),
    ] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "{path}");
    }
}

#[tokio::test]
async fn pricing_is_derived_from_the_catalogue_fixture() {
    let (money, _) = fake_money(200, json!({})).await;
    let catalog = money.catalog().await.unwrap();
    let shown = plans(&catalog);
    let ids: Vec<&str> = shown.iter().map(|p| p.plan_id.as_str()).collect();
    // Individual (seats 1) before family, month before year; the product
    // without `plus` is not a plan.
    assert_eq!(
        ids,
        [
            "individual_monthly",
            "individual_yearly",
            "family_monthly",
            "family_yearly"
        ]
    );
    let first = &shown[0];
    assert_eq!(first.price_key, "k_solo_m");
    // Only the price Money publishes a trial for carries one.
    assert_eq!(first.trial_days, 0);
    assert_eq!(shown[1].trial_days, 7);
    assert_eq!(shown[3].trial_days, 0);
    assert_eq!(first.interval, "month");
    assert!(shown.iter().all(|plan| plan.access_days == 0));
    assert!(!first.family && shown[2].family && shown[2].seats == 4);
    assert_eq!(
        first.prices,
        vec![("gbp".to_string(), 1000), ("usd".to_string(), 1100)]
    );
}

#[test]
fn a_one_time_licence_pass_keeps_its_access_term() {
    let mut value = catalog_fixture(&[]);
    value["spec"]["products"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "key": "weekend", "features": {"plus": "true", "seats": "1"},
            "licence": {"scheme": "sylphx-offline-ed25519-v1", "plan": "plus",
                        "token_product": "puzzled", "key": "plus-key",
                        "term": {"unit": "days", "count": 3}},
            "prices": [{"key": "weekend_once", "unit_amounts": {"USD": "99", "GBP": "79"}}]
        }));
    let catalog = parsed(value);
    let (pass, _) = checkout_plan(&catalog, "individual_once", "gbp").unwrap();
    assert_eq!(pass.price_key, "weekend_once");
    assert_eq!(pass.interval, "");
    assert_eq!(pass.access_days, 3);
    assert_eq!(pass.trial_days, 0);
    assert_eq!(pass.prices, vec![("gbp".into(), 79), ("usd".into(), 99)]);
}

#[test]
fn a_one_time_pass_without_a_positive_day_term_is_not_sold() {
    let mut value = catalog_fixture(&[]);
    value["spec"]["products"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "key": "bad-once", "features": {"plus": "true", "seats": "1"},
            "prices": [{"key": "bad_once", "unit_amounts": {"USD": "99"}}]
        }));
    assert!(checkout_plan(&parsed(value.clone()), "individual_once", "usd").is_none());

    let product_index = value["spec"]["products"].as_array().unwrap().len() - 1;
    value["spec"]["products"][product_index]["licence"] =
        json!({"term": {"unit": "days", "count": 0}});
    assert!(checkout_plan(&parsed(value.clone()), "individual_once", "usd").is_none());
    value["spec"]["products"][product_index]["licence"] =
        json!({"term": {"unit": "months", "count": 3}});
    assert!(checkout_plan(&parsed(value), "individual_once", "usd").is_none());
}

#[test]
fn an_archived_or_unpriced_price_is_not_sold() {
    let archived = parsed(catalog_fixture(&["k_fam_y"]));
    assert_eq!(plans(&archived).len(), 3);
    assert!(checkout_plan(&archived, "family_yearly", "").is_none());
    assert!(checkout_plan(&archived, "family_monthly", "").is_some());
    let mut weekly = catalog_fixture(&[]);
    weekly["spec"]["products"][1]["prices"][0]["recurring_interval"] = json!("week");
    assert!(checkout_plan(&parsed(weekly), "individual_monthly", "").is_none());
    assert!(plans(&Catalog::default()).is_empty());
}

#[test]
fn split_tax_keys_keep_one_offer_and_checkout_never_switches_currency() {
    let mut value = catalog_fixture(&[]);
    let prices = value["spec"]["products"][1]["prices"]
        .as_array_mut()
        .unwrap();
    let base = prices
        .iter_mut()
        .find(|price| price["key"] == "k_solo_m")
        .unwrap();
    base["unit_amounts"] = json!({"GBP": "500", "HKD": "3800"});
    prices.push(json!({"key":"k_solo_m_exclusive", "recurring_interval":"month", "tax_behavior":"exclusive", "unit_amounts":{"USD":"500", "CAD":"800"}}));
    let catalog = parsed(value.clone());
    let offer = plans(&catalog)
        .into_iter()
        .find(|plan| plan.plan_id == "individual_monthly")
        .unwrap();
    assert_eq!(offer.prices.len(), 4);
    let (usd, currency) = checkout_plan(&catalog, "individual_monthly", "USD").unwrap();
    assert_eq!(currency, "usd");
    assert_eq!(usd.price_key, "k_solo_m_exclusive");
    assert_eq!(usd.tax_behavior, "exclusive");
    assert_eq!(
        checkout_plan(&catalog, "individual_monthly", "gbp")
            .unwrap()
            .0
            .price_key,
        "k_solo_m"
    );
    assert!(checkout_plan(&catalog, "individual_monthly", "jpy").is_none());
    value["spec"]["products"][1]["prices"][0]["unit_amounts"]["USD"] = json!("500");
    assert!(checkout_plan(&parsed(value), "individual_monthly", "usd").is_none());
}

#[tokio::test]
async fn regional_catalog_projects_all_prices_and_routes_guest_checkout_to_the_quoted_key() {
    use axum::body::to_bytes;
    use serde_json::Value;

    let (money, fake) = fake_money(200, json!({})).await;
    let wire: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/tryit-money-catalog.json"
    ))
    .unwrap();
    assert_eq!(
        wire["spec"]["products"]
            .as_array()
            .unwrap()
            .iter()
            .map(|product| product["prices"].as_array().unwrap().len())
            .sum::<usize>(),
        10
    );
    fake.lock().unwrap().catalog = wire;

    // Checkout needs a configured pool, but this fixture omits the optional
    // processor session ID, so no alias is stored and it never opens a DB connection.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgresql://localhost/unused_fixture")
        .unwrap();
    fake.lock().unwrap().omit_processor_id = true;
    let app = crate::router(crate::AppState::new(Some(pool)).with_money(Some(money)));
    let request = |rpc: &str, body: Value| {
        Request::post(format!("/puzzled.v1.BillingService/{rpc}"))
            .header("content-type", "application/json")
            .header("connect-protocol-version", "1")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let res = app
        .clone()
        .oneshot(request("ListPlans", json!({})))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let res: Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 65_536).await.unwrap()).unwrap();
    assert_eq!(res["salesOpen"], true);
    assert_eq!(res["familyMaxMembers"], 4);
    let plans = res["plans"].as_array().unwrap();
    assert_eq!(plans.len(), 5);
    for (id, lookup_key, usd, cad, eur, gbp, hkd) in [
        (
            "individual_once",
            "puzzled_starter_unlock",
            300,
            500,
            300,
            300,
            2800,
        ),
        (
            "individual_monthly",
            "plus_individual_monthly",
            500,
            800,
            500,
            500,
            3800,
        ),
        (
            "individual_yearly",
            "plus_individual_yearly",
            5000,
            8000,
            5000,
            5000,
            38000,
        ),
        (
            "family_monthly",
            "plus_family_monthly",
            900,
            1200,
            900,
            900,
            6800,
        ),
        (
            "family_yearly",
            "plus_family_yearly",
            9000,
            12000,
            9000,
            9000,
            68000,
        ),
    ] {
        let plan = plans.iter().find(|plan| plan["id"] == id).unwrap();
        if id == "individual_once" {
            assert_eq!(plan["accessDays"], 3);
        }
        let prices = plan["prices"].as_array().unwrap();
        assert_eq!(
            prices
                .iter()
                .map(|price| price["currency"].as_str().unwrap())
                .collect::<Vec<_>>(),
            [
                "aud", "cad", "eur", "gbp", "hkd", "idr", "jpy", "krw", "myr", "nzd", "php", "sgd",
                "thb", "twd", "usd", "vnd"
            ]
        );
        for price in prices {
            let tax = if price["currency"] == "usd" || price["currency"] == "cad" {
                "exclusive"
            } else {
                "inclusive"
            };
            assert_eq!(price["taxBehavior"], tax, "{id} {price}");
        }
        let item = |currency, amount| {
            let price = prices
                .iter()
                .find(|price| price["currency"] == currency)
                .unwrap();
            assert_eq!(price["unitAmountMinor"], amount, "{id} {currency}");
        };
        for (currency, minor) in [
            ("usd", usd),
            ("cad", cad),
            ("eur", eur),
            ("gbp", gbp),
            ("hkd", hkd),
        ] {
            item(currency, minor.to_string());
            let expected = if matches!(currency, "usd" | "cad") {
                format!("{lookup_key}_exclusive")
            } else {
                lookup_key.to_string()
            };
            let res = app
                .clone()
                .oneshot(request(
                    "CreateCheckout",
                    json!({
                        "planId": id, "locale": "en-US", "currency": currency,
                        "immediateSupplyConsent": id == "individual_once",
                    }),
                ))
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK, "{id} {currency}");
            let body = fake.lock().unwrap().sessions.pop().unwrap();
            assert_eq!(body["line_items"][0]["price"], expected);
            assert_eq!(body["currency_code"], currency.to_ascii_uppercase());
        }
    }
    let res = app
        .oneshot(request(
            "CreateCheckout",
            json!({
                "planId": "individual_yearly", "locale": "en-US", "currency": "xyz",
            }),
        ))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert!(fake.lock().unwrap().sessions.is_empty());
}
