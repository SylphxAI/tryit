use sylphx::money::{
    CancelScheduledCustomerSubscriptionPlanChangeRequest, ChangeCustomerSubscriptionPlanRequest,
    CustomerSubscription, GetCustomerSubscriptionRequest, PlanChangeEffective,
    PreviewCustomerSubscriptionPlanChangeRequest, PreviewCustomerSubscriptionPlanChangeResponse,
    ProrationBehavior, SubscriptionPaymentBehavior,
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

    pub(crate) async fn subscription_detail(
        &self,
        id: &str,
        subject: &str,
    ) -> Result<CustomerSubscription, MoneyError> {
        let mut request = GetCustomerSubscriptionRequest::default();
        request.name = self.subscription_name(id).await?;
        let name = request.name.clone();
        let sub = self
            .sdk
            .money()
            .customer_subscriptions()
            .get(request)
            .await
            .map_err(|error| self.map_sdk_error(error))?;
        Self::verified_subscription(sub, &name, subject)
    }

    fn verified_subscription(
        sub: CustomerSubscription,
        name: &str,
        subject: &str,
    ) -> Result<CustomerSubscription, MoneyError> {
        if sub.name != name
            || sub.subject.as_ref().and_then(|s| s.end_user.as_deref()) != Some(subject)
        {
            return Err(MoneyError::Unavailable(
                "subscription ownership mismatch".into(),
            ));
        }
        Ok(sub)
    }

    pub(crate) async fn change_plan(
        &self,
        id: &str,
        subject: &str,
        product: &str,
        price: &str,
        key: &str,
        immediate_quote: Option<&str>,
    ) -> Result<CustomerSubscription, MoneyError> {
        let mut request = ChangeCustomerSubscriptionPlanRequest::default();
        request.name = self.subscription_name(id).await?;
        request.product = product.into();
        request.price = price.into();
        if let Some(quote) = immediate_quote {
            request.effective = Some(PlanChangeEffective::Immediate);
            request.proration_behavior = Some(ProrationBehavior::AlwaysInvoice);
            request.payment_behavior = Some(SubscriptionPaymentBehavior::PendingIfIncomplete);
            request.quote_token = quote.into();
        } else {
            request.effective = Some(PlanChangeEffective::PeriodEnd);
        }
        let name = request.name.clone();
        let headers = [("Idempotency-Key".into(), key.into())];
        let sub = sylphx::Client::new(WithHeaders {
            transport: self.sdk.transport(),
            headers: &headers,
        })
        .money()
        .customer_subscriptions()
        .change_plan(request)
        .await
        .map_err(|error| self.map_sdk_error(error))?;
        Self::verified_subscription(sub, &name, subject)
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
