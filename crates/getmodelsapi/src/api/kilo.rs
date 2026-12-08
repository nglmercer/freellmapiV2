//! Kilo models API client.

use crate::types::{Model, ProviderConfig};
use crate::utils::http::{get_json, HttpConfig};

use super::providers::{complete_pricing, free_tier_from_pricing};
use std::time::Duration;

fn parse_features(m: &serde_json::Value) -> Vec<String> {
    let inputs: Vec<String> = m
        .get("architecture")
        .and_then(|a| a.get("input_modalities"))
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_lowercase()))
                .collect()
        })
        .unwrap_or_default();
    let mut features = Vec::new();
    if inputs.iter().any(|s| s == "text") {
        features.push("chat".into());
    }
    if inputs.iter().any(|s| s == "image") {
        features.push("vision".into());
    }
    if inputs.iter().any(|s| s == "audio") {
        features.push("audio".into());
        features.push("audio_input".into());
    }
    if inputs.iter().any(|s| s == "video") {
        features.push("video_input".into());
    }
    if m.get("supported_parameters")
        .and_then(|v| v.as_array())
        .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some("tools")))
    {
        features.push("tools".into());
    }
    if features.is_empty() {
        features.push("chat".into());
    }
    features
}

/// Parse Kilo's OpenAI-compatible gateway catalog. Gateway prices are already
/// USD/token, matching the legacy server pricing columns.
pub(crate) fn parse_gateway_models(value: &serde_json::Value) -> Vec<Model> {
    let Some(arr) = value.get("data").and_then(|d| d.as_array()) else {
        return Vec::new();
    };

    let mut models = Vec::with_capacity(arr.len());
    for m in arr {
        let id = m
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if id.is_empty() {
            continue;
        }
        let name = m
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or(&id)
            .to_string();
        let pricing = complete_pricing(m.get("pricing"), "prompt", "completion");
        let free_tier = m
            .get("isFree")
            .and_then(|v| v.as_bool())
            .map(Some)
            .unwrap_or_else(|| free_tier_from_pricing(&id, pricing));
        let gateway = m
            .get("inference_provider_ids")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .find(|s| !s.is_empty() && *s != "virtual")
            })
            .map(str::to_string);

        models.push(Model {
            id: id.clone(),
            name,
            provider: "kilo".into(),
            gateway,
            context_window: m
                .get("context_length")
                .and_then(|v| v.as_i64())
                .filter(|&n| n != 0)
                .unwrap_or(0),
            supported_features: parse_features(m),
            pricing,
            url: Some(format!("https://kilo.ai/models/{id}")),
            description: m
                .get("description")
                .and_then(|v| v.as_str())
                .map(|s| s.chars().take(300).collect::<String>())
                .filter(|s| !s.is_empty()),
            free_tier,
        });
    }
    models
}

/// Fetch models from Kilo's public gateway catalog. A key is optional:
/// anonymous and authenticated accounts see the same machine-readable catalog.
pub async fn fetch_models_from_kilo(provider: &ProviderConfig) -> Vec<Model> {
    let url = format!("{}/models", provider.base_url.trim_end_matches('/'));
    let mut headers = vec![
        (
            "HTTP-Referer".into(),
            std::env::var("HTTP_REFERER").unwrap_or_else(|_| "http://localhost:3000".into()),
        ),
        ("X-Title".into(), "GetModels API".into()),
    ];
    if let Some(api_key) = &provider.api_key {
        headers.push(("Authorization".into(), format!("Bearer {api_key}")));
    }
    let config = HttpConfig {
        headers,
        timeout: Duration::from_secs(10),
        ..Default::default()
    };

    match get_json(&url, &config).await {
        Ok(value) => parse_gateway_models(&value),
        Err(e) => {
            tracing::error!("Failed to fetch models from Kilo: {e}");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn gateway_catalog_preserves_auto_free_and_per_token_prices() {
        let parsed = parse_gateway_models(&json!({"data":[
            {
                "id":"kilo-auto/free",
                "name":"Auto Free",
                "description":"free router",
                "architecture":{"input_modalities":["text","audio","video"],"output_modalities":["text"]},
                "supported_parameters":["tools"],
                "pricing":{"prompt":"0","completion":"0"},
                "context_length":256000,
                "isFree":true,
                "inference_provider_ids":[]
            },
            {
                "id":"paid/model",
                "name":"Paid",
                "architecture":{"input_modalities":["text","image"],"output_modalities":["text"]},
                "pricing":{"prompt":"0.000002","completion":"0.00001"},
                "context_length":1000,
                "isFree":false,
                "inference_provider_ids":["virtual","upstream"]
            },
            {
                "id":"audio-file/model",
                "name":"Audio File",
                "architecture":{"input_modalities":["text","audio","file"],"output_modalities":["text"]},
                "pricing":{"prompt":"0","completion":"0"},
                "context_length":1000,
                "isFree":true
            }
        ]}));
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].id, "kilo-auto/free");
        assert_eq!(parsed[0].free_tier, Some(true));
        assert_eq!(parsed[0].context_window, 256000);
        assert!(parsed[0].supported_features.contains(&"tools".to_string()));
        assert!(parsed[0]
            .supported_features
            .contains(&"audio_input".to_string()));
        assert!(parsed[0]
            .supported_features
            .contains(&"video_input".to_string()));
        assert_eq!(
            parsed[1].pricing,
            Some(crate::types::Pricing {
                prompt: 0.000002,
                completion: 0.00001
            })
        );
        assert_eq!(parsed[1].free_tier, Some(false));
        assert_eq!(parsed[1].gateway.as_deref(), Some("upstream"));
        assert!(parsed[1].supported_features.contains(&"vision".to_string()));
        assert!(!parsed[2].supported_features.contains(&"vision".to_string()));
        assert!(parsed[2]
            .supported_features
            .contains(&"audio_input".to_string()));
    }
}
