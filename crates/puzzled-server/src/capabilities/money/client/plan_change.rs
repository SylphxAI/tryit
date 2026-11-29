use sylphx::money::{
    CancelScheduledCustomerSubscriptionPlanChangeRequest, ChangeCustomerSubscriptionPlanRequest,
    CustomerSubscription, PlanChangeEffective, PreviewCustomerSubscriptionPlanChangeRequest,
    PreviewCustomerSubscriptionPlanChangeResponse, ProrationBehavior,
};

use super::transport::{segment, WithHeaders};
use super::{Money, MoneyError};

impl Money {
    async fn subscription_name(&self, id: &str) -> Result<String, MoneyError> {
        if id.is_empty() || segment(id) != id {
            return Err(MoneyError::Unavailable("bad subscription name".into()));
        }
        Ok(format!(
            "{}/customer_subscriptions/{id}",
            self.environment_resource().await?
        ))
    }

    pub(crate) async fn quote_plan_change(
        &self,
        id: &str,
        product: &str,
        price: &str,
        effective: PlanChangeEffective,
    ) -> Result<PreviewCustomerSubscriptionPlanChangeResponse, MoneyError> {
        let mut request = PreviewCustomerSubscriptionPlanChangeRequest::default();
        request.name = self.subscription_name(id).await?;
        request.product = product.into();
        request.price = price.into();
        request.proration_behavior = Some(ProrationBehavior::AlwaysInvoice);
        request.effective = Some(effective);
        self.sdk
            .money()
            .customer_subscriptions()
            .preview_plan_change(request)
            .await
            .map_err(|error| self.map_sdk_error(error))
    }

    pub(crate) async fn schedule_plan_change(
        &self,
        id: &str,
        product: &str,
        price: &str,
        key: &str,
    ) -> Result<CustomerSubscription, MoneyError> {
        let mut request = ChangeCustomerSubscriptionPlanRequest::default();
        request.name = self.subscription_name(id).await?;
        request.product = product.into();
        request.price = price.into();
        request.effective = Some(PlanChangeEffective::PeriodEnd);
        let headers = [("Idempotency-Key".into(), key.into())];
        sylphx::Client::new(WithHeaders {
            transport: self.sdk.transport(),
            headers: &headers,
        })
        .money()
        .customer_subscriptions()
        .change_plan(request)
        .await
        .map_err(|error| self.map_sdk_error(error))
    }

    pub(crate) async fn undo_plan_change(
        &self,
        id: &str,
        key: &str,
    ) -> Result<CustomerSubscription, MoneyError> {
        let mut request = CancelScheduledCustomerSubscriptionPlanChangeRequest::default();
        request.name = self.subscription_name(id).await?;
        let headers = [("Idempotency-Key".into(), key.into())];
        sylphx::Client::new(WithHeaders {
            transport: self.sdk.transport(),
            headers: &headers,
        })
        .money()
        .customer_subscriptions()
        .cancel_scheduled_plan_change(request)
        .await
        .map_err(|error| self.map_sdk_error(error))
    }
}
