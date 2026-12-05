use connectrpc::{
    ConnectError, ErrorCode, RequestContext, Response, ServiceRequest, ServiceResult,
};

use super::super::identity::{require_identity, require_purchase_allowed};
use super::family::{family_view, store_family_active};
use super::plan_change;
use super::{account, internal, BillingConnectService, LOG_TARGET};
use crate::proto::puzzled::v1::{
    CancelSubscriptionResponse, CreatePortalRequest, CreatePortalResponse, GetSubscriptionRequest,
    GetSubscriptionResponse, ResumeSubscriptionResponse, SettledCheckout,
};
use puzzled_capabilities::billing::service;
use puzzled_capabilities::money::{
    checkout as money_checkout, checkout_aliases, client::Subscription, pricing, Money, MoneyError,
};

pub(super) async fn get_subscription(
    billing: &BillingConnectService,
    ctx: RequestContext,
    request: ServiceRequest<'_, GetSubscriptionRequest>,
) -> ServiceResult<GetSubscriptionResponse> {
    let identity = require_identity(&ctx)?;
    let mut response = GetSubscriptionResponse {
        sales_open: billing.state.sales_open().await,
        source: "none".to_string(),
        ..Default::default()
    };
    let Some(pool) = billing.state.pool.as_ref() else {
        return Response::ok(response);
    };
    if !service::is_account_id(&identity.user_id) {
        return Response::ok(response);
    }
    let request = request.to_owned_message();
    let money = billing.state.money.as_ref();
    let entitlement = service::access(pool, money, &identity.user_id)
        .await
        .map_err(internal("subscription_unavailable"))?;
    response.entitled = entitlement.entitled;
    if let Some(owner) = &entitlement.family_owner {
        response.source = "family".to_string();
        response.family = family_view(billing, pool, owner, false).await?.into();
    } else if let Some(ends) = entitlement.trial_ends_ms {
        response.source = "trial".to_string();
        response.trial_ends_ms = Some(ends);
    } else if entitlement.entitled {
        response.source = "plus".to_string();
        if store_family_active(billing, &identity.user_id).await {
            response.family = family_view(billing, pool, &identity.user_id, true)
                .await?
                .into();
        }
        // The subscription behind it, when there is one (a manual grant
        // has none). A read that fails leaves the access answer standing.
        let Some(money) = money else {
            return Ok(Response::new(response).with_header("cache-control", "private, no-store"));
        };
        match player_subscriptions(billing, money, &identity.user_id).await {
            Ok(subs) => {
                if let Some((_, sub)) = subs.iter().find(|(_, s)| s.live()) {
                    // A Tryit-referred account's first paid subscription is
                    // queued for Tryit (one row per account and event, so
                    // this is idempotent). Money sends Puzzled no webhook,
                    // so the page the buyer returns to is where it is
                    // noticed. Failing to queue never fails the read.
                    if let Err(error) = crate::capabilities::tryit_conversions::enqueue_purchase(
                        pool,
                        &identity.user_id,
                    )
                    .await
                    {
                        tracing::warn!(target: LOG_TARGET, %error, "tryit purchase not queued");
                    }
                    let catalog = match money.catalog().await {
                        Ok(catalog) => Some(catalog),
                        Err(error) => {
                            puzzled_capabilities::shared::wide_event::record_money_failure(
                                "money_catalog_failed",
                                &error,
                            );
                            None
                        }
                    };
                    let plans = catalog
                        .as_deref()
                        .map(pricing::variants)
                        .unwrap_or_default();
                    let plan = plans.iter().find(|p| sub.price_keys.contains(&p.price_key));
                    if !identity.is_delegated() {
                        if let Some((subject, owned)) = plan_change::owned_recurring(&subs, &plans)
                        {
                            response.scheduled_plan_change =
                                plan_change::scheduled(owned, &plans).into();
                            if owned.has_pending_plan_change && request.include_plan_change_details
                            {
                                response.pending_plan_change =
                                    Some(pending_plan_change_view(money, &owned.id, subject).await)
                                        .into();
                            } else if owned.renews() && !owned.has_pending_plan_change {
                                for plan in plan_change::alternatives(owned, &plans) {
                                    response.changeable_plan_ids.push(plan.plan_id.clone());
                                    if plan_change::immediate_upgrade(owned, &plans, plan) {
                                        response
                                            .immediate_upgrade_plan_ids
                                            .push(plan.plan_id.clone());
                                    }
                                }
                            }
                        }
                    }
                    response.status = Some(sub.status.clone());
                    response.cancel_at_period_end = sub.cancel_at_period_end;
                    response.current_period_end_ms =
                        sub.current_period_end.map(|t| t.timestamp_millis());
                    response.subscription_trial_end_ms =
                        sub.trial_end.map(|t| t.timestamp_millis());
                    if let Some(plan) = plan {
                        response.plan_id = Some(plan.plan_id.clone());
                        if plan.family {
                            response.family = family_view(billing, pool, &identity.user_id, true)
                                .await?
                                .into();
                        }
                    }
                }
            }
            Err(error) => {
                puzzled_capabilities::shared::wide_event::record_money_failure(
                    "money_subscriptions_failed",
                    &error,
                );
            }
        }
    }
    // An observation is not admission. Never make the response wait on
    // metric storage or another Money answer; unknown answers are excluded.
    let Some(money) = money else {
        return Ok(Response::new(response).with_header("cache-control", "private, no-store"));
    };
    let observed_pool = pool.clone();
    let observed_money = money.clone();
    let observed_user = identity.user_id.clone();
    let paid = matches!(response.source.as_str(), "plus" | "family");
    tokio::spawn(async move {
        match observed_money
            .try_check(
                &observed_user,
                puzzled_capabilities::money::access::FEATURE_PLUS,
            )
            .await
        {
            Ok(_) => {
                puzzled_capabilities::metrics::audience(&observed_pool, &observed_user, paid).await;
            }
            Err(error) => {
                puzzled_capabilities::shared::wide_event::record_money_failure(
                    "money_audience_check_failed",
                    &error,
                );
            }
        }
    });
    // Analytics readback is additive: a missing or refused receipt never changes access.
    if !request.checkout_session_id.is_empty() {
        let subjects = billing.player_subjects(&identity.user_id).await;
        response.settled_checkout =
            settled_checkout(pool, money, &request.checkout_session_id, &subjects)
                .await
                .into();
    }
    Ok(Response::new(response).with_header("cache-control", "private, no-store"))
}

async fn pending_plan_change_view(
    money: &Money,
    subscription_id: &str,
    subject: &str,
) -> crate::proto::puzzled::v1::PendingPlanChange {
    match money.subscription_detail(subscription_id, subject).await {
        Ok(detail) => detail
            .pending_plan_change
            .map(|pending| plan_change::pending_view(&pending))
            .unwrap_or_else(|| {
                puzzled_capabilities::shared::wide_event::record_money_anomaly(
                    "money_pending_plan_change_missing",
                    "subscription_detail omitted pending_plan_change",
                );
                crate::proto::puzzled::v1::PendingPlanChange {
                    payment_state: "pending".into(),
                    ..Default::default()
                }
            }),
        Err(error) => {
            puzzled_capabilities::shared::wide_event::record_money_failure(
                "money_subscription_detail_failed",
                &error,
            );
            crate::proto::puzzled::v1::PendingPlanChange {
                payment_state: "pending".into(),
                ..Default::default()
            }
        }
    }
}

async fn settled_checkout(
    pool: &sqlx::PgPool,
    money: &Money,
    id: &str,
    subjects: &[String],
) -> Option<SettledCheckout> {
    let alias = checkout_aliases::canonical(pool, id).await;
    let receipt = money
        .settled_checkout(id, alias.as_deref().unwrap_or(id), subjects)
        .await?;
    Some(SettledCheckout {
        order_id: receipt.order_id,
        amount_minor: receipt.amount_minor,
        currency: receipt.currency,
        ..Default::default()
    })
}

pub(super) async fn create_portal(
    billing: &BillingConnectService,
    ctx: RequestContext,
    request: ServiceRequest<'_, CreatePortalRequest>,
) -> ServiceResult<CreatePortalResponse> {
    let identity = account(&ctx)?;
    require_purchase_allowed(&identity)?;
    let (_, money) = billing.store()?;
    let req = request.to_owned_message();
    let subs = player_subscriptions(billing, money, &identity.user_id)
        .await
        .map_err(|e| internal("portal_unavailable")(e.to_string()))?;
    let Some((subj, sub)) = subs.iter().find(|(_, s)| s.live()).or_else(|| subs.first()) else {
        return Err(ConnectError::new(
            ErrorCode::FailedPrecondition,
            "no_billing_account",
        ));
    };
    let back = format!(
        "{}{}/settings/subscription",
        money.public_url(),
        money_checkout::locale_prefix(req.locale.trim())
    );
    let url = money
        .portal_url_for_subscription(subj, Some(&sub.id), &back)
        .await
        .map_err(|e| internal("portal_unavailable")(e.to_string()))?;
    Response::ok(CreatePortalResponse {
        url,
        ..Default::default()
    })
}

pub(super) async fn cancel_subscription(
    billing: &BillingConnectService,
    ctx: RequestContext,
) -> ServiceResult<CancelSubscriptionResponse> {
    let identity = account(&ctx)?;
    let (_, money) = billing.store()?;
    let subs = player_subscriptions(billing, money, &identity.user_id)
        .await
        .map_err(|e| internal("cancel_unavailable")(e.to_string()))?;
    let Some((_, sub)) = subs.iter().find(|(_, s)| s.renews()) else {
        return Err(ConnectError::new(
            ErrorCode::FailedPrecondition,
            "no_subscription",
        ));
    };
    // Access runs to the end of the paid period; no refund is promised.
    money
        .cancel_at_period_end(&sub.id)
        .await
        .map_err(|e| internal("cancel_unavailable")(e.to_string()))?;
    Response::ok(CancelSubscriptionResponse {
        access_ends_at_ms: sub.current_period_end.map_or(0, |t| t.timestamp_millis()),
        ..Default::default()
    })
}

pub(super) async fn resume_subscription(
    billing: &BillingConnectService,
    ctx: RequestContext,
) -> ServiceResult<ResumeSubscriptionResponse> {
    let identity = account(&ctx)?;
    require_purchase_allowed(&identity)?;
    let (_, money) = billing.store()?;
    let subs = player_subscriptions(billing, money, &identity.user_id)
        .await
        .map_err(|e| internal("resume_unavailable")(e.to_string()))?;
    let Some((_, sub)) = subs
        .iter()
        .find(|(_, s)| s.live() && s.cancel_at_period_end)
    else {
        return Err(ConnectError::new(
            ErrorCode::FailedPrecondition,
            "nothing_to_resume",
        ));
    };
    money
        .resume(&sub.id)
        .await
        .map_err(|e| internal("resume_unavailable")(e.to_string()))?;
    Response::ok(ResumeSubscriptionResponse::default())
}

pub(super) async fn player_subscriptions(
    billing: &BillingConnectService,
    money: &Money,
    user_id: &str,
) -> Result<Vec<(String, Subscription)>, MoneyError> {
    let mut out: Vec<(String, Subscription)> = Vec::new();
    for subj in billing.player_subjects(user_id).await {
        for sub in money.subscriptions(&subj).await? {
            if !out.iter().any(|(_, existing)| existing.id == sub.id) {
                out.push((subj.clone(), sub));
            }
        }
    }
    Ok(out)
}
