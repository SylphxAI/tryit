//! The price list, read from Money's `price_catalogs/default`. Money is the one
//! source of prices, plans and seats: nothing here names a price key, an
//! amount, a currency or a seat count. A plan is derived from the catalogue:
//! a product whose `features` contain `plus`, ranked by its `seats` limit
//! (`1` is individual, above `1` is family), sold at a price picked by
//! `recurring_interval` or as a one-time purchase. A licence-backed one-time
//! pass carries Money's access term as `access_days`. Adding a plan is a catalogue change only.

use super::access::{FEATURE_PLUS, FEATURE_SEATS};
use sylphx::money::{Catalog, LicenceTermUnit, Price, Product};

/// One plan as the pricing page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanPrices {
    /// `individual_monthly`, `family_yearly`, ...: derived from the seats
    /// limit and the interval, and only used between the page and this api.
    pub plan_id: String,
    /// The catalogue price key checkout sells.
    pub price_key: String,
    pub product_key: String,
    pub tax_behavior: String,
    pub interval: String,
    pub family: bool,
    pub seats: u32,
    /// Free trial days before the first charge; 0 when none.
    pub trial_days: u32,
    /// Days a one-time licence pass grants access; 0 for subscriptions.
    /// Unbounded one-time purchases are never exposed as cheap Plus passes.
    pub access_days: u32,
    /// (lower-case currency, minor units); sorted by code.
    pub prices: Vec<(String, i64)>,
}

impl PlanPrices {
    /// One-off non-renewing digital pass (UK CCR 2013 Reg 37), as opposed to a
    /// recurring subscription (UK CCR 2013 Reg 36).
    #[must_use]
    pub fn is_one_time_pass(&self) -> bool {
        self.interval.is_empty()
    }
}

fn seats_of(product: &Product) -> u32 {
    product
        .features
        .get(FEATURE_SEATS)
        .and_then(|seats| seats.trim().parse().ok())
        .unwrap_or(1)
}

fn sold(price: &Price) -> Option<&'static str> {
    if price.archived || price.unit_amounts.is_empty() {
        return None;
    }
    match price.recurring_interval.as_str() {
        "month" => Some("monthly"),
        "year" => Some("yearly"),
        "" => Some("once"),
        _ => None,
    }
}

fn amounts(price: &Price) -> Vec<(String, i64)> {
    price
        .unit_amounts
        .iter()
        .filter_map(|(code, minor)| Some((code.to_ascii_lowercase(), minor.trim().parse().ok()?)))
        .collect()
}

/// The plans Money currently sells: individual before family, month before
/// year. Where two products share a kind and interval, the smaller seats
/// limit wins.
#[must_use]
pub fn variants(catalog: &Catalog) -> Vec<PlanPrices> {
    let mut found: Vec<PlanPrices> = Vec::new();
    let Some(spec) = &catalog.spec else {
        return found;
    };
    for product in spec
        .products
        .iter()
        .filter(|p| p.features.contains_key(FEATURE_PLUS))
    {
        let seats = seats_of(product);
        let family = seats > 1;
        for price in &product.prices {
            let Some(word) = sold(price) else { continue };
            let access_days = product
                .licence
                .as_ref()
                .and_then(|licence| licence.term.as_ref())
                .filter(|term| term.unit == Some(LicenceTermUnit::Days))
                .and_then(|term| u32::try_from(term.count).ok())
                .unwrap_or_default();
            // A missing or malformed term must fail closed. Otherwise a cheap
            // one-time price could become a permanent Plus unlock.
            if word == "once" && access_days == 0 {
                continue;
            }
            let kind = if family { "family" } else { "individual" };
            found.push(PlanPrices {
                plan_id: format!("{kind}_{word}"),
                price_key: price.key.clone(),
                product_key: product.key.clone(),
                tax_behavior: price.tax_behavior.clone(),
                interval: price.recurring_interval.clone(),
                family,
                seats,
                trial_days: u32::try_from(price.trial_days).unwrap_or_default(),
                access_days,
                prices: amounts(price),
            });
        }
    }
    found.sort_by(|a, b| {
        (a.family, a.interval == "year", a.seats).cmp(&(b.family, b.interval == "year", b.seats))
    });
    found
}

/// One displayed offer per plan, with disjoint currency prices from the same
/// product. An overlapping currency has no unambiguous checkout key.
#[must_use]
pub fn plans(catalog: &Catalog) -> Vec<PlanPrices> {
    let variants = variants(catalog);
    let mut offers: Vec<PlanPrices> = Vec::new();
    for variant in &variants {
        if offers.iter().any(|offer| offer.plan_id == variant.plan_id) {
            continue;
        }
        let mut offer = variant.clone();
        let mut currencies = std::collections::BTreeMap::new();
        for sibling in variants.iter().filter(|sibling| {
            sibling.plan_id == variant.plan_id && sibling.product_key == variant.product_key
        }) {
            for (currency, minor) in &sibling.prices {
                currencies
                    .entry(currency.clone())
                    .and_modify(|amount| *amount = None)
                    .or_insert(Some(*minor));
            }
        }
        offer.prices = currencies
            .into_iter()
            .filter_map(|(currency, minor)| Some((currency, minor?)))
            .collect();
        offers.push(offer);
    }
    offers.retain(|offer| !offer.prices.is_empty());
    offers
}

/// Resolve the processor key for an explicit quote currency. Never fall back
/// to a different currency when the browser supplied one.
#[must_use]
pub fn checkout_plan(
    catalog: &Catalog,
    plan_id: &str,
    currency: &str,
) -> Option<(PlanPrices, String)> {
    let offer = plans(catalog).into_iter().find(|p| p.plan_id == plan_id)?;
    let requested = currency.trim().to_ascii_lowercase();
    let currency = if requested.is_empty() {
        if offer.prices.iter().any(|(code, _)| code == "usd") {
            "usd".to_string()
        } else {
            offer.prices.first()?.0.clone()
        }
    } else {
        requested
    };
    if !offer.prices.iter().any(|(code, _)| code == &currency) {
        return None;
    }
    let plan = variants(catalog).into_iter().find(|variant| {
        variant.plan_id == plan_id
            && variant.product_key == offer.product_key
            && variant.prices.iter().any(|(code, _)| code == &currency)
    })?;
    Some((plan, currency))
}
