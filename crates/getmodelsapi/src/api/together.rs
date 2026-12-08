//! Together models API client.

use crate::types::{Model, ProviderConfig};

use super::providers::{complete_pricing, free_tier_from_pricing};
use crate::utils::http::{get_json, HttpConfig};
use std::time::Duration;

/// Fetch models from Together's `/models` endpoint.
pub async fn fetch_models_from_together(provider: &ProviderConfig) -> Vec<Model> {
    let Some(api_key) = &provider.api_key else {
        return Vec::new();
    };

    let url = format!("{}/models", provider.base_url);
    let config = HttpConfig {
        headers: vec![("Authorization".into(), format!("Bearer {api_key}"))],
        timeout: Duration::from_secs(10),
        ..Default::default()
    };

    match get_json(&url, &config).await {
        Ok(value) => {
            let mut models = Vec::new();
            if let Some(arr) = value.as_array() {
                for m in arr {
                    let id = m
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let name = m
                        .get("display_name")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&id)
                        .to_string();
                    let pricing = complete_pricing(m.get("pricing"), "input", "output");
                    let free_tier = free_tier_from_pricing(&id, pricing);
                    models.push(Model {
                        id: id.clone(),
                        name,
                        provider: "together".into(),
                        gateway: Some("together".into()),
                        context_window: m
                            .get("context_length")
                            .and_then(|v| v.as_i64())
                            .filter(|&n| n != 0)
                            .unwrap_or(4096),
                        supported_features: vec!["chat".into(), "completion".into()],
                        pricing,
                        url: Some(format!("https://api.together.xyz/models/{id}")),
                        description: None,
                        free_tier,
                    });
                }
            }
            models
        }
        Err(e) => {
            tracing::error!("Failed to fetch models from Together: {e}");
            Vec::new()
        }
    }
}
