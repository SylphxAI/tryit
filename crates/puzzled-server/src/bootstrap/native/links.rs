use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};

use super::{AppState, APP_ID};

#[derive(Clone, Default)]
pub(super) struct Links {
    app_prefix: Option<String>,
    fingerprints: Vec<String>,
}

impl Links {
    pub(super) fn from_settings(read: impl Fn(&str) -> Option<String>) -> Self {
        Self {
            app_prefix: read("TRYIT_IOS_APP_ID_PREFIX")
                .map(|v| v.trim().to_owned())
                .filter(|v| {
                    v.len() == 10
                        && v.bytes()
                            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                }),
            fingerprints: read("TRYIT_ANDROID_SHA256_FINGERPRINTS")
                .and_then(|v| {
                    v.split(',')
                        .map(|s| {
                            let s = s.trim();
                            (s.len() == 95
                                && s.split(':').count() == 32
                                && s.split(':').all(|part| {
                                    part.len() == 2 && part.bytes().all(|b| b.is_ascii_hexdigit())
                                }))
                            .then(|| s.to_ascii_uppercase())
                        })
                        .collect::<Option<Vec<_>>>()
                })
                .unwrap_or_default(),
        }
    }

    pub(super) fn apple(&self) -> Value {
        match &self.app_prefix {
            Some(id) => {
                json!({"applinks": { "details": [{"appIDs": [format!("{id}.{APP_ID}")], "components": [{"/": "/games"},{"/": "/games/*"}]}] }})
            }
            None => json!({}),
        }
    }

    pub(super) fn android(&self) -> Value {
        if self.fingerprints.is_empty() {
            return json!([]);
        }
        json!([{"relation": ["delegate_permission/common.handle_all_urls"], "target": {
            "namespace": "android_app", "package_name": APP_ID, "sha256_cert_fingerprints": self.fingerprints
        }}])
    }
}

pub(super) async fn apple(State(state): State<AppState>) -> Json<Value> {
    Json(state.native.links.apple())
}
pub(super) async fn android(State(state): State<AppState>) -> Json<Value> {
    Json(state.native.links.android())
}
