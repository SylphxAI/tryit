//! The price list, read from Money's `catalogs/default`. Money is the one
//! source of prices, plans and seats: nothing here names a price key, an
//! amount, a currency or a seat count. A plan is derived from the catalogue:
//! a product whose `features` contain `plus`, ranked by its `seats` limit
//! (`1` is individual, above `1` is family), sold at a price picked by
//! `recurring_interval` or as a one-time purchase. A licence-backed one-time
//! pass carries Money's access term as `access_days`. Adding a plan is a catalogue change only.

use super::access::{FEATURE_PLUS, FEATURE_SEATS};
use super::client::{Catalog, CatalogPrice, CatalogProduct};

/// One plan as the pricing page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanPrices {
    /// `individual_monthly`, `family_yearly`, ...: derived from the seats
    /// limit and the interval, and only used between the page and this api.
    pub plan_id: String,
    /// The catalogue price key checkout sells.
    pub price_key: String,
    pub product_key: String,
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

fn seats_of(product: &CatalogProduct) -> u32 {
    product
        .features
        .get(FEATURE_SEATS)
        .and_then(|seats| seats.trim().parse().ok())
        .unwrap_or(1)
}

fn sold(price: &CatalogPrice) -> Option<&'static str> {
    if price.archived || price.unit_amounts.is_empty() {
        return None;
    }
    match price.recurring_interval.as_deref() {
        Some("month") => Some("monthly"),
        Some("year") => Some("yearly"),
        None | Some("") => Some("once"),
        _ => None,
    }
}

fn amounts(price: &CatalogPrice) -> Vec<(String, i64)> {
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
pub fn plans(catalog: &Catalog) -> Vec<PlanPrices> {
    let mut found: Vec<PlanPrices> = Vec::new();
    for product in catalog
        .spec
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
                .filter(|licence| licence.term.unit == "days")
                .map_or(0, |licence| licence.term.count);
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
                interval: price.recurring_interval.clone().unwrap_or_default(),
                family,
                seats,
                trial_days: price.trial_days,
                access_days,
                prices: amounts(price),
            });
        }
    }
    found.sort_by(|a, b| {
        (a.family, a.interval == "year", a.seats).cmp(&(b.family, b.interval == "year", b.seats))
    });
    found.dedup_by(|later, first| later.plan_id == first.plan_id);
    found
}

/// The plan `plan_id` names, when Money sells it.
#[must_use]
pub fn plan(catalog: &Catalog, plan_id: &str) -> Option<PlanPrices> {
    plans(catalog).into_iter().find(|p| p.plan_id == plan_id)
}

/// The catalogue price behind a plan.
#[must_use]
pub fn price_of<'a>(catalog: &'a Catalog, plan: &PlanPrices) -> Option<&'a CatalogPrice> {
    catalog.prices().find(|price| price.key == plan.price_key)
}
