use connectrpc::ConnectError;

use super::family::{family_handle, new_invite_code, resolve_family_handle};

#[test]
fn invite_codes_are_ten_unambiguous_characters() -> Result<(), ConnectError> {
    let code = new_invite_code()?;
    assert_eq!(code.len(), 10);
    assert!(code
        .bytes()
        .all(|b| b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789".contains(&b)));
    assert!(code != new_invite_code()?);
    Ok(())
}

#[test]
fn family_references_are_scoped_and_actions_accept_only_owned_handles() -> Result<(), ConnectError>
{
    let rows = vec![("member-a".into(), Some("Player".into()), 0)];
    let handle = family_handle("test-key", "owner-a", "member-a")?;
    assert!(!handle.contains("member-a"));
    assert_eq!(
        resolve_family_handle("test-key", "owner-a", &handle, &rows)?,
        Some("member-a")
    );
    assert_eq!(
        resolve_family_handle("test-key", "owner-b", &handle, &rows)?,
        None
    );
    assert_eq!(
        resolve_family_handle("test-key", "owner-a", "member-a", &rows)?,
        None
    );
    assert_eq!(
        resolve_family_handle("test-key", "owner-a", "unknown", &rows)?,
        None
    );
    assert_eq!(
        resolve_family_handle("other-key", "owner-a", &handle, &rows)?,
        None
    );
    Ok(())
}

#[tokio::test]
async fn plan_changes_reject_guests_and_delegated_credentials_before_billing() {
    use super::{plan_change, BillingConnectService};
    use crate::capabilities::identity_access::adapters::{
        auth_session::{encode_identity, VERIFIED_IDENTITY_HEADER},
        platform_jwt::VerifiedIdentity,
    };
    use crate::proto::puzzled::v1::{
        ChangePlanRequest, PreviewPlanChangeRequest, UndoPlanChangeRequest,
    };
    use axum::http::HeaderMap;
    use connectrpc::{ErrorCode, RequestContext};

    let service = BillingConnectService::new(crate::AppState::default());
    for (user_id, actor, expected) in [
        ("guest", None, ErrorCode::Unauthenticated),
        (
            "0190a0a0-0000-7000-8000-000000000001",
            Some("actor"),
            ErrorCode::PermissionDenied,
        ),
    ] {
        let mut headers = HeaderMap::new();
        headers.insert(
            VERIFIED_IDENTITY_HEADER,
            encode_identity(&VerifiedIdentity {
                user_id: user_id.into(),
                display_name: None,
                email: None,
                actor: actor.map(str::to_owned),
            })
            .unwrap(),
        );
        let ctx = RequestContext::new(headers);
        assert_eq!(
            plan_change::preview(&service, ctx.clone(), PreviewPlanChangeRequest::default())
                .await
                .unwrap_err()
                .code,
            expected
        );
        assert_eq!(
            plan_change::change(&service, ctx.clone(), ChangePlanRequest::default())
                .await
                .unwrap_err()
                .code,
            expected
        );
        assert_eq!(
            plan_change::undo(&service, ctx, UndoPlanChangeRequest::default())
                .await
                .unwrap_err()
                .code,
            expected
        );
    }
}

#[test]
fn plan_changes_isolate_store_items_one_off_passes_and_other_live_subscriptions() {
    use super::plan_change::{alternatives, immediate_upgrade, owned_recurring};
    use crate::capabilities::money::{
        client::{Catalog, Subscription},
        pricing::plans,
    };
    use serde_json::json;

    let catalog: Catalog = serde_json::from_value(json!({"spec":{"products":[
        {"key":"plus","features":{"plus":"true"},"prices":[
            {"key":"m","recurring_interval":"month","unit_amounts":{"USD":"500"}},
            {"key":"y","recurring_interval":"year","unit_amounts":{"USD":"5000"}}
        ]},
        {"key":"tryit_family","features":{"plus":"true","seats":"4"},"prices":[
            {"key":"fm","recurring_interval":"month","unit_amounts":{"USD":"900"}},
            {"key":"fy","recurring_interval":"year","unit_amounts":{"USD":"9000"}}
        ]},
        {"key":"pass","features":{"plus":"true"},"licence":{"term":{"unit":"days","count":3}},
         "prices":[{"key":"once","unit_amounts":{"USD":"300"}}]},
        {"key":"credits","prices":[{"key":"credit_pack","unit_amounts":{"USD":"300"}}]}
    ]}}))
    .unwrap();
    let plans = plans(&catalog);
    let sub = Subscription {
        id: "csb_1".into(),
        status: "active".into(),
        source: "stripe".into(),
        cancel_at_period_end: false,
        current_period_end: None,
        trial_end: None,
        currency_code: "usd".into(),
        price_keys: vec!["m".into()],
        scheduled_plan_change: None,
        has_pending_plan_change: false,
    };
    let mut rows = vec![("owner".into(), sub.clone())];
    let (owner, owned) = owned_recurring(&rows, &plans).unwrap();
    assert_eq!(owner, "owner");
    assert_eq!(
        alternatives(owned, &plans)
            .map(|p| p.price_key.as_str())
            .collect::<Vec<_>>(),
        ["y", "fm", "fy"]
    );
    let fm = plans.iter().find(|p| p.price_key == "fm").unwrap();
    let fy = plans.iter().find(|p| p.price_key == "fy").unwrap();
    let m = plans.iter().find(|p| p.price_key == "m").unwrap();
    assert!(immediate_upgrade(owned, &plans, fm));
    assert!(!immediate_upgrade(owned, &plans, fy));
    let mut pending = sub.clone();
    pending.has_pending_plan_change = true;
    assert!(!immediate_upgrade(&pending, &plans, fm));
    pending.has_pending_plan_change = false;
    pending.price_keys = vec!["fm".into()];
    assert!(!immediate_upgrade(&pending, &plans, m));
    rows[0].1.source = "apple".into();
    assert!(owned_recurring(&rows, &plans).is_none());
    rows[0].1 = sub.clone();
    rows[0].1.price_keys = vec!["once".into()];
    assert!(owned_recurring(&rows, &plans).is_none());
    rows.push(("alias".into(), sub));
    assert!(owned_recurring(&rows, &plans).is_none());
}

#[test]
fn recovery_is_projected_only_for_verified_customer_action() {
    let mut pending = sylphx::money::PendingPlanChange::default();
    pending.recovery_url = "https://invoice.stripe.com/i/synthetic".into();
    assert!(super::plan_change::pending_view(&pending)
        .recovery_url
        .is_empty());
    pending.payment_state = Some(sylphx::money::PlanChangePaymentState::Failed);
    assert!(super::plan_change::pending_view(&pending)
        .recovery_url
        .is_empty());
    pending.payment_state = Some(sylphx::money::PlanChangePaymentState::ActionRequired);
    let view = super::plan_change::pending_view(&pending);
    assert_eq!(view.payment_state, "action_required");
    assert_eq!(view.recovery_url, pending.recovery_url);
}
