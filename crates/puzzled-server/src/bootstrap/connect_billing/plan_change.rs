use connectrpc::{ConnectError, ErrorCode, RequestContext, Response, ServiceResult};
use sylphx::money::{CustomerSubscription, PlanChangeEffective, PlanChangePaymentState};

use super::super::identity::require_purchase_allowed;
use super::subscription::player_subscriptions;
use super::{account, internal, BillingConnectService};
use crate::proto::puzzled::v1::{
    ChangePlanRequest, ChangePlanResponse, PendingPlanChange, PlanChangeTiming,
    PreviewPlanChangeRequest, PreviewPlanChangeResponse, ScheduledPlanChange,
    UndoPlanChangeRequest, UndoPlanChangeResponse,
};
use puzzled_capabilities::money::{client::Subscription, pricing::PlanPrices, Money, MoneyError};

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

fn immediate_error(error: MoneyError) -> ConnectError {
    if matches!(&error, MoneyError::Refused { code, .. } if code == "FAILED_PRECONDITION") {
        return ConnectError::new(ErrorCode::FailedPrecondition, "plan_quote_changed");
    }
    money_error(error)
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
) -> Option<(&'a str, &'a Subscription)> {
    // Refuse ambiguous accounts rather than mutating a different subscription
    // from the one the person sees. Store-managed plans stay in their store.
    let mut live = subscriptions.iter().filter(|(_, sub)| sub.live());
    let (subject, sub) = live.next()?;
    if live.next().is_some() || sub.source != "stripe" || sub.price_keys.len() != 1 {
        return None;
    }
    plans
        .iter()
        .any(|p| !p.is_one_time_pass() && sub.price_keys.contains(&p.price_key))
        .then_some((subject.as_str(), sub))
}

pub(super) fn alternatives<'a>(
    sub: &'a Subscription,
    plans: &'a [PlanPrices],
) -> impl Iterator<Item = &'a PlanPrices> {
    let current = plans.iter().find(|p| sub.price_keys.contains(&p.price_key));
    let available = move |p: &PlanPrices| {
        !p.is_one_time_pass()
            && current.is_some_and(|current| p.plan_id != current.plan_id)
            && p.prices
                .iter()
                .any(|(currency, _)| currency == &sub.currency_code)
    };
    plans.iter().filter(move |p| {
        available(p)
            && plans
                .iter()
                .filter(|other| other.plan_id == p.plan_id && available(other))
                .count()
                == 1
    })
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

pub(super) fn immediate_upgrade(
    sub: &Subscription,
    plans: &[PlanPrices],
    target: &PlanPrices,
) -> bool {
    sub.status == "active"
        && sub.scheduled_plan_change.is_none()
        && !sub.has_pending_plan_change
        && target.family
        && plans.iter().any(|plan| {
            !plan.family
                && sub.price_keys.contains(&plan.price_key)
                && plan.interval == target.interval
        })
}

pub(super) fn pending_view(change: &sylphx::money::PendingPlanChange) -> PendingPlanChange {
    let (state, recovery) = match change.payment_state.as_ref() {
        Some(PlanChangePaymentState::ActionRequired) => {
            ("action_required", change.recovery_url.clone())
        }
        Some(PlanChangePaymentState::Failed) => ("failed", String::new()),
        _ => ("pending", String::new()),
    };
    PendingPlanChange {
        payment_state: state.into(),
        recovery_url: recovery,
        ..Default::default()
    }
}

fn immediate_result(
    result: CustomerSubscription,
    plan: &PlanPrices,
) -> Result<ChangePlanResponse, ConnectError> {
    if let Some(pending) = result.pending_plan_change {
        if pending.product != plan.product_key || pending.price != plan.price_key {
            return Err(unavailable());
        }
        return Ok(ChangePlanResponse {
            pending_plan_change: Some(pending_view(&pending)).into(),
            ..Default::default()
        });
    }
    if !matches!(&result.items[..], [item] if item.price == plan.price_key) {
        return Err(unavailable());
    }
    Ok(ChangePlanResponse {
        applied: true,
        ..Default::default()
    })
}

async fn owned<'a>(
    billing: &'a BillingConnectService,
    ctx: &RequestContext,
) -> Result<(&'a Money, String, Subscription, Vec<PlanPrices>), ConnectError> {
    let identity = account(ctx)?;
    require_purchase_allowed(&identity)?;
    let (_, money) = billing.store()?;
    let subs = player_subscriptions(billing, money, &identity.user_id)
        .await
        .map_err(money_error)?;
    let catalog = money.catalog().await.map_err(money_error)?;
    let plans = puzzled_capabilities::money::pricing::variants(&catalog);
    let (subject, sub) = owned_recurring(&subs, &plans).ok_or_else(unavailable)?;
    Ok((money, subject.to_owned(), sub.clone(), plans))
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
    let (money, _, sub, plans) = owned(billing, &ctx).await?;
    if !sub.renews() || sub.has_pending_plan_change || !billing.state.sales_open().await {
        return Err(unavailable());
    }
    let plan = alternatives(&sub, &plans)
        .find(|p| p.plan_id == req.plan_id)
        .ok_or_else(unavailable)?;
    let timing = match req.timing.as_known() {
        Some(PlanChangeTiming::Immediate) => {
            if !immediate_upgrade(&sub, &plans, plan) {
                return Err(unavailable());
            }
            PlanChangeEffective::Immediate
        }
        Some(PlanChangeTiming::PeriodEnd) => PlanChangeEffective::PeriodEnd,
        _ => {
            return Err(ConnectError::new(
                ErrorCode::InvalidArgument,
                "plan_change_timing_invalid",
            ))
        }
    };
    let immediate = timing == PlanChangeEffective::Immediate;
    let quote = money
        .quote_plan_change(&sub.id, &plan.product_key, &plan.price_key, timing)
        .await
        .map_err(money_error)?;
    if immediate && quote.quote_token.is_empty() {
        return Err(unavailable());
    }
    Ok(Response::new(PreviewPlanChangeResponse {
        currency: quote.currency_code,
        credit_minor: quote.credit_minor,
        charge_minor: quote.charge_minor,
        amount_due_now_minor: quote.amount_due_now_minor,
        effective_at_ms: time_ms(&quote.effective_time).ok_or_else(unavailable)?,
        next_renewal_at_ms: time_ms(&quote.next_renewal_time).ok_or_else(unavailable)?,
        quote_token: quote.quote_token,
        ..Default::default()
    })
    .with_header("cache-control", "private, no-store"))
}

pub(super) async fn change(
    billing: &BillingConnectService,
    ctx: RequestContext,
    req: ChangePlanRequest,
) -> ServiceResult<ChangePlanResponse> {
    let (money, subject, sub, plans) = owned(billing, &ctx).await?;
    if !sub.renews() || sub.has_pending_plan_change || !billing.state.sales_open().await {
        return Err(unavailable());
    }
    let plan = alternatives(&sub, &plans)
        .find(|p| p.plan_id == req.plan_id)
        .ok_or_else(unavailable)?;
    let immediate_quote = match req.timing.as_known() {
        Some(PlanChangeTiming::Immediate) if immediate_upgrade(&sub, &plans, plan) => {
            if req.quote_token.is_empty() {
                return Err(ConnectError::new(
                    ErrorCode::InvalidArgument,
                    "plan_quote_required",
                ));
            }
            Some(req.quote_token.as_str())
        }
        Some(PlanChangeTiming::PeriodEnd) if req.quote_token.is_empty() => None,
        _ => return Err(unavailable()),
    };
    let key = request_key(
        &sub,
        &req.request_id,
        if immediate_quote.is_some() {
            "immediate"
        } else {
            "schedule"
        },
    )?;
    let result = money
        .change_plan(
            &sub.id,
            &subject,
            &plan.product_key,
            &plan.price_key,
            &key,
            immediate_quote,
        )
        .await
        .map_err(if immediate_quote.is_some() {
            immediate_error
        } else {
            money_error
        })?;
    if immediate_quote.is_some() {
        return Ok(Response::new(immediate_result(result, plan)?)
            .with_header("cache-control", "private, no-store"));
    }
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
    let (money, _, sub, _) = owned(billing, &ctx).await?;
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
