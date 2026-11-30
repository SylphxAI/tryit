use std::sync::Arc;
use std::time::{Duration, Instant};

use sylphx::money::{Catalog, GetCatalogRequest};

use super::{Money, MoneyError};

/// How long a read catalogue is reused.
pub const CATALOG_CACHE_TTL: Duration = Duration::from_secs(300);
pub(super) type CatalogSlot = Option<(Instant, Arc<Catalog>)>;

impl Money {
    /// The default catalogue, cached five minutes.
    pub async fn catalog(&self) -> Result<Arc<Catalog>, MoneyError> {
        if let Some((at, catalog)) = self.catalog.lock().ok().and_then(|c| c.clone()) {
            if at.elapsed() < CATALOG_CACHE_TTL {
                return Ok(catalog);
            }
        }
        let environment = self.environment_resource().await?;
        let mut request = GetCatalogRequest::default();
        request.name = format!("{environment}/price_catalogs/default");
        let catalog = Arc::new(
            crate::shared::verification_timing::money(
                self.sdk.money().price_catalogs().get(request),
            )
            .await
            .map_err(|error| self.map_sdk_error(error))?,
        );
        if let Ok(mut slot) = self.catalog.lock() {
            *slot = Some((Instant::now(), catalog.clone()));
        }
        Ok(catalog)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::http::{Method, StatusCode, Uri};
    use axum::{Json, Router};
    use serde_json::json;
    use tokio::net::TcpListener;

    use super::Money;

    #[tokio::test]
    async fn catalogue_get_requests_the_default_price_catalogue(
    ) -> Result<(), Box<dyn std::error::Error>> {
        const PATH: &str = "/v1/orgs/o/projects/p/envs/e/price_catalogs/default";
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        let fake = Router::new().fallback(move |method: Method, uri: Uri| {
            let seen = Arc::clone(&seen);
            async move {
                let correct = method == Method::GET && uri == PATH;
                seen.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push((method, uri.to_string()));
                if correct {
                    (
                        StatusCode::OK,
                        Json(json!({"spec": {"products": [{"key": "example"}]}})),
                    )
                } else {
                    (StatusCode::NOT_FOUND, Json(json!({"code": "not_found"})))
                }
            }
        });
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let server = tokio::spawn(async move { axum::serve(listener, fake).await });
        let money = Money::new(
            &format!("http://{addr}/v1/orgs/o/projects/p/envs/e"),
            "sk_test",
            "https://puzzled.test",
        );

        let catalogue = money.catalog().await;
        server.abort();
        // An attempt at /catalogs/default fails even if retried on the right path.
        assert_eq!(
            *requests
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            [(Method::GET, PATH.to_owned())],
        );
        let catalogue = catalogue.map_err(|error| std::io::Error::other(error.to_string()))?;
        let spec = catalogue.spec.as_ref().ok_or("missing catalogue spec")?;
        assert_eq!(spec.products.len(), 1);
        assert_eq!(spec.products[0].key, "example");
        Ok(())
    }
}
