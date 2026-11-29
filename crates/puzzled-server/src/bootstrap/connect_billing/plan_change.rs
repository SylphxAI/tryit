use connectrpc::{ConnectError, ErrorCode, RequestContext, Response, ServiceResult};
use sylphx::money::PlanChangeEffective;

use super::super::identity::require_purchase_allowed;
use super::subscription::player_subscriptions;
use super::{account, internal, BillingConnectService};
use crate::capabilities::money::{client::Subscription, pricing::PlanPrices, Money, MoneyError};
use crate::proto::puzzled::v1::{
    ChangePlanRequest, ChangePlanResponse, PlanChangeTiming, PreviewPlanChangeRequest,
    PreviewPlanChangeResponse, ScheduledPlanChange, UndoPlanChangeRequest, UndoPlanChangeResponse,
};

fn unavailable() -> ConnectError {
    ConnectError::new(ErrorCode::FailedPrecondition, "plan_change_unavailable")
}

fn money_error(error: MoneyError) -> ConnectError {
    match error {
        MoneyError::Refused { status: 409, .. } => {
            ConnectError::new(ErrorCode::Aborted, "plan_change_conflict")
        }
        MoneyError::Refused { .. } => unavailable(),
        error => internal("plan_change_unavailable")(error.to_string()),
    }
}

fn time_ms(value: &str) -> Option<i64> {
    value
        .parse::<jiff::Timestamp>()
        .ok()
        .map(|t| t.as_millisecond())
}

pub(super) fn owned_recurring<'a>(
    subscriptions: &'a [(String, Subscription)],
    plans: &[PlanPrices],
) -> Option<&'a Subscription> {
    // Refuse ambiguous accounts rather than mutating a different subscription
    // from the one the person sees. Store-managed plans stay in their store.
    let mut live = subscriptions.iter().filter(|(_, sub)| sub.live());
    let (_, sub) = live.next()?;
    if live.next().is_some() || sub.source != "stripe" || sub.price_keys.len() != 1 {
        return None;
    }
    plans
        .iter()
        .any(|p| !p.is_one_time_pass() && sub.price_keys.contains(&p.price_key))
        .then_some(sub)
}

pub(super) fn alternatives<'a>(
    sub: &'a Subscription,
    plans: &'a [PlanPrices],
) -> impl Iterator<Item = &'a PlanPrices> {
    plans
        .iter()
        .filter(|p| !p.is_one_time_pass() && !sub.price_keys.contains(&p.price_key))
}

pub(super) fn scheduled(sub: &Subscription, plans: &[PlanPrices]) -> Option<ScheduledPlanChange> {
    let change = sub.scheduled_plan_change.as_ref()?;
    let plan = plans.iter().find(|p| {
        !p.is_one_time_pass() && p.product_key == change.product && p.price_key == change.price
    })?;
    Some(ScheduledPlanChange {
        plan_id: plan.plan_id.clone(),
        effective_at_ms: time_ms(&change.effective_time)?,
        ..Default::default()
    })
}

async fn owned<'a>(
    billing: &'a BillingConnectService,
    ctx: &RequestContext,
) -> Result<(&'a Money, Subscription, Vec<PlanPrices>), ConnectError> {
    let identity = account(ctx)?;
    require_purchase_allowed(&identity)?;
    let (_, money) = billing.store()?;
    let subs = player_subscriptions(billing, money, &identity.user_id)
        .await
        .map_err(money_error)?;
    let catalog = money.catalog().await.map_err(money_error)?;
    let plans = crate::capabilities::money::pricing::plans(&catalog);
    let sub = owned_recurring(&subs, &plans)
        .ok_or_else(unavailable)?
        .clone();
    Ok((money, sub, plans))
}

fn request_key(sub: &Subscription, request_id: &str, verb: &str) -> Result<String, ConnectError> {
    let id = uuid::Uuid::parse_str(request_id)
        .map_err(|_| ConnectError::new(ErrorCode::InvalidArgument, "request_id_invalid"))?;
    Ok(format!("tryit-plan-{verb}-{}-{id}", sub.id))
}

pub(super) async fn preview(
    billing: &BillingConnectService,
    ctx: RequestContext,
    req: PreviewPlanChangeRequest,
) -> ServiceResult<PreviewPlanChangeResponse> {
    let (money, sub, plans) = owned(billing, &ctx).await?;
    if !sub.renews() || !billing.state.sales_open().await {
        return Err(unavailable());
    }
    let plan = alternatives(&sub, &plans)
        .find(|p| p.plan_id == req.plan_id)
        .ok_or_else(unavailable)?;
    let timing = match req.timing.as_known() {
        Some(PlanChangeTiming::Immediate) => PlanChangeEffective::Immediate,
        Some(PlanChangeTiming::PeriodEnd) => PlanChangeEffective::PeriodEnd,
        _ => {
            return Err(ConnectError::new(
                ErrorCode::InvalidArgument,
                "plan_change_timing_invalid",
            ))
        }
    };
    let quote = money
        .quote_plan_change(&sub.id, &plan.product_key, &plan.price_key, timing)
        .await
        .map_err(money_error)?;
    Response::ok(PreviewPlanChangeResponse {
        currency: quote.currency_code,
        credit_minor: quote.credit_minor,
        charge_minor: quote.charge_minor,
        amount_due_now_minor: quote.amount_due_now_minor,
        effective_at_ms: time_ms(&quote.effective_time).ok_or_else(unavailable)?,
        next_renewal_at_ms: time_ms(&quote.next_renewal_time).ok_or_else(unavailable)?,
        ..Default::default()
    })
}

pub(super) async fn change(
    billing: &BillingConnectService,
    ctx: RequestContext,
    req: ChangePlanRequest,
) -> ServiceResult<ChangePlanResponse> {
    let (money, sub, plans) = owned(billing, &ctx).await?;
    // Money currently has no native action-required recovery contract. Do not
    // initiate an immediate payment we cannot let a buyer complete here.
    if req.timing.as_known() != Some(PlanChangeTiming::PeriodEnd)
        || !sub.renews()
        || !billing.state.sales_open().await
    {
        return Err(unavailable());
    }
    let plan = alternatives(&sub, &plans)
        .find(|p| p.plan_id == req.plan_id)
        .ok_or_else(unavailable)?;
    let key = request_key(&sub, &req.request_id, "schedule")?;
    let result = money
        .schedule_plan_change(&sub.id, &plan.product_key, &plan.price_key, &key)
        .await
        .map_err(money_error)?;
    let confirmed = result
        .scheduled_plan_change
        .is_some_and(|s| s.product == plan.product_key && s.price == plan.price_key);
    if !confirmed {
        return Err(unavailable());
    }
    Response::ok(ChangePlanResponse {
        applied: false,
        ..Default::default()
    })
}

pub(super) async fn undo(
    billing: &BillingConnectService,
    ctx: RequestContext,
    req: UndoPlanChangeRequest,
) -> ServiceResult<UndoPlanChangeResponse> {
    let (money, sub, _) = owned(billing, &ctx).await?;
    let key = request_key(&sub, &req.request_id, "undo")?;
    if sub.scheduled_plan_change.is_some() {
        let result = money
            .undo_plan_change(&sub.id, &key)
            .await
            .map_err(money_error)?;
        if result.scheduled_plan_change.is_some() {
            return Err(unavailable());
        }
    }
    Response::ok(UndoPlanChangeResponse::default())
}
