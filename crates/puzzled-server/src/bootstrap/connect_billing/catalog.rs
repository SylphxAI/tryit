use connectrpc::{Response, ServiceResult};

use super::BillingConnectService;
use crate::proto::puzzled::v1::{ListPlansResponse, Plan, PlanPrice};
use puzzled_capabilities::money::pricing;

pub(super) async fn list_plans(
    billing: &BillingConnectService,
) -> ServiceResult<ListPlansResponse> {
    let mut response = ListPlansResponse {
        sales_open: false,
        ..Default::default()
    };
    let Some(money) = &billing.state.money else {
        return Response::ok(response);
    };
    // Prices are Money's `price_catalogs/default`; nothing is priced here.
    // Money unreachable: no plans and sales closed ("Purchases open
    // shortly"), never an error page.
    let Ok(catalog) = money.catalog().await else {
        return Response::ok(response);
    };
    let sold = pricing::plans(&catalog);
    let variants = pricing::variants(&catalog);
    // The family size is the catalogue's `seats` limit, not a number
    // written here.
    response.family_max_members = sold
        .iter()
        .filter(|plan| plan.family)
        .map(|plan| plan.seats)
        .max()
        .unwrap_or(0);
    response.plans = sold
        .into_iter()
        .map(|plan| Plan {
            id: plan.plan_id.clone(),
            family: plan.family,
            interval: plan.interval,
            trial_days: i32::try_from(plan.trial_days).unwrap_or(0),
            access_days: i32::try_from(plan.access_days).unwrap_or(0),
            prices: plan
                .prices
                .into_iter()
                .map(|(currency, unit_amount_minor)| {
                    let tax_behavior = variants
                        .iter()
                        .find(|variant| {
                            variant.plan_id == plan.plan_id
                                && variant.product_key == plan.product_key
                                && variant.prices.iter().any(|(code, _)| code == &currency)
                        })
                        .map(|variant| variant.tax_behavior.clone())
                        .unwrap_or_default();
                    PlanPrice {
                        currency,
                        unit_amount_minor,
                        tax_behavior,
                        ..Default::default()
                    }
                })
                .collect(),
            ..Default::default()
        })
        .collect();
    response.sales_open = !response.plans.is_empty();
    Response::ok(response)
}
