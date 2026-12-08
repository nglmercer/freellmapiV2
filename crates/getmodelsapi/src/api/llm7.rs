//! LLM7 public model catalog client.

use crate::types::{Model, Pricing, ProviderConfig};
use crate::utils::http::{get_json, HttpConfig};

use super::providers::{complete_pricing, free_tier_from_pricing};
use std::time::Duration;

fn parse_features(m: &serde_json::Value, id: &str) -> Vec<String> {
    let modalities = m.get("modalities");
    let inputs: Vec<&str> = modalities
        .and_then(|v| v.get("input"))
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    let outputs: Vec<&str> = modalities
        .and_then(|v| v.get("output"))
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    let mut features = Vec::new();
    if inputs.contains(&"text") && outputs.contains(&"text") {
        features.push("chat".into());
    }
    if inputs.contains(&"image") {
        features.push("vision".into());
    }
    if inputs.contains(&"audio") {
        features.push("audio".into());
        features.push("audio_input".into());
    }
    if inputs.contains(&"video") {
        features.push("video_input".into());
    }
    if outputs.contains(&"image") {
        features.push("image".into());
    }
    if m.get("tools_calling").and_then(|v| v.as_bool()) == Some(true) {
        features.push("tools".into());
    }
    if id.contains("embed") {
        features.push("embeddings".into());
    }
    if features.is_empty() {
        features.push("chat".into());
    }
    features
}

/// LLM7 publishes token prices per million tokens. The discovery wire type
/// and server legacy columns use USD/token, so convert explicitly.
fn parse_pricing(m: &serde_json::Value) -> Option<Pricing> {
    let pricing = m.get("pricing").filter(|p| !p.is_null())?;
    if pricing.get("unit").and_then(|v| v.as_str()) != Some("1M tokens") {
        return None;
    }
    let mut pricing = complete_pricing(Some(pricing), "input", "output")?;
    pricing.prompt /= 1_000_000.0;
    pricing.completion /= 1_000_000.0;
    Some(pricing)
}

pub(crate) fn parse_models(value: &serde_json::Value) -> Vec<Model> {
    let Some(arr) = value.get("data").and_then(|d| d.as_array()) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|m| {
            let id = m.get("id").and_then(|v| v.as_str())?.to_string();
            let is_openai_chat = m.get("model_type").and_then(|v| v.as_str()) == Some("chat")
                && m.get("schema_endpoints")
                    .and_then(|v| v.as_array())
                    .is_some_and(|endpoints| {
                        endpoints.iter().any(|v| v.as_str() == Some("openai"))
                    });
            if id.is_empty() || !is_openai_chat {
                return None;
            }
            let pricing = parse_pricing(m);
            // `usage_based_only=false` is the catalog's explicit marker for
            // models available on the free/anonymous quota. Missing evidence
            // remains unknown; paid usage-only rows are not free-tier evidence.
            let free_tier = match m.get("usage_based_only").and_then(|v| v.as_bool()) {
                Some(usage_based_only) => Some(!usage_based_only),
                None => free_tier_from_pricing(&id, pricing),
            };
            Some(Model {
                name: id.clone(),
                id: id.clone(),
                provider: "llm7".into(),
                gateway: m
                    .get("owned_by")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                context_window: m
                    .get("context_window")
                    .and_then(|v| {
                        v.as_i64()
                            .or_else(|| v.get("tokens").and_then(|tokens| tokens.as_i64()))
                    })
                    .filter(|&n| n != 0)
                    .unwrap_or(0),
                supported_features: parse_features(m, &id),
                pricing,
                url: Some(format!("https://llm7.io/models/{id}")),
                description: None,
                free_tier,
            })
        })
        .collect()
}

/// Fetch LLM7's public OpenAI-compatible catalog. A key is optional for the
/// catalog; anonymous inference is represented by `usage_based_only=false`.
pub async fn fetch_models_from_llm7(provider: &ProviderConfig) -> Vec<Model> {
    let url = format!("{}/models", provider.base_url.trim_end_matches('/'));
    let mut headers = Vec::new();
    if let Some(api_key) = &provider.api_key {
        headers.push(("Authorization".into(), format!("Bearer {api_key}")));
    }
    let config = HttpConfig {
        headers,
        timeout: Duration::from_secs(10),
        ..Default::default()
    };
    match get_json(&url, &config).await {
        Ok(value) => parse_models(&value),
        Err(e) => {
            tracing::error!("Failed to fetch models from LLM7: {e}");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_free_quota_and_converts_prices_to_usd_per_token() {
        let models = parse_models(&json!({"data":[
            {
                "id":"gpt-oss:20b",
                "model_type":"chat",
                "schema_endpoints":["openai"],
                "owned_by":"openai",
                "usage_based_only":false,
                "tools_calling":true,
                "pricing":{"input":0.03,"output":0.1,"unit":"1M tokens"},
                "modalities":{"input":["text"],"output":["text"]},
                "context_window":{"tokens":128000}
            },
            {
                "id":"paid-model",
                "model_type":"chat",
                "schema_endpoints":["openai"],
                "usage_based_only":true,
                "pricing":{"input":1.0,"output":2.0,"unit":"1M tokens"},
                "modalities":{"input":["text","image"],"output":["text"]},
                "context_window":1000
            },
            {
                "id":"whisper-large-v3",
                "model_type":"audio_to_text",
                "schema_endpoints":["audio"],
                "usage_based_only":true,
                "modalities":{"input":["audio"],"output":["text"]}
            }
        ]}));
        assert_eq!(models.len(), 2);
        assert!(!models.iter().any(|m| m.id == "whisper-large-v3"));
        assert_eq!(models[0].free_tier, Some(true));
        assert_eq!(models[0].context_window, 128000);
        assert!(models[0].supported_features.contains(&"tools".to_string()));
        let pricing = models[0].pricing.unwrap();
        assert!((pricing.prompt - 0.00000003).abs() < f64::EPSILON * 10.0);
        assert!((pricing.completion - 0.0000001).abs() < f64::EPSILON * 10.0);
        assert_eq!(models[1].free_tier, Some(false));
        assert!(models[1].supported_features.contains(&"vision".to_string()));
    }

    #[test]
    fn missing_usage_marker_does_not_fabricate_free_evidence() {
        let models = parse_models(
            &json!({"data":[{"id":"x","model_type":"chat","schema_endpoints":["openai"],"modalities":{"input":["text"],"output":["text"]}}]}),
        );
        assert_eq!(models[0].free_tier, None);
    }

    #[test]
    fn price_value_rejects_negative_or_invalid_values() {
        assert_eq!(super::super::providers::price_value(Some(&json!(-1))), None);
        assert_eq!(
            super::super::providers::price_value(Some(&json!("bad"))),
            None
        );
    }
}
