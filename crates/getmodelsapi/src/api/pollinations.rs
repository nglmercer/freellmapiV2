//! Pollinations public model catalog client.

use crate::types::{Model, ProviderConfig};
use crate::utils::http::{get_json, HttpConfig};
use std::time::Duration;

fn features(input: &[&str], output: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    if input.contains(&"text") && output.contains(&"text") {
        out.push("chat".into());
    }
    if input.contains(&"image") {
        out.push("vision".into());
    }
    if input.contains(&"audio") {
        out.push("audio".into());
        out.push("audio_input".into());
    }
    if input.contains(&"video") {
        out.push("video_input".into());
    }
    if output.contains(&"image") {
        out.push("image".into());
    }
    if out.is_empty() {
        out.push("chat".into());
    }
    out
}

pub(crate) fn parse_models(value: &serde_json::Value) -> Vec<Model> {
    let Some(arr) = value.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|m| {
            let id = m.get("name").and_then(|v| v.as_str())?.to_string();
            if id.is_empty() {
                return None;
            }
            let inputs: Vec<&str> = m
                .get("input_modalities")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
                .unwrap_or_default();
            let outputs: Vec<&str> = m
                .get("output_modalities")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
                .unwrap_or_default();
            let free_tier = m
                .get("tier")
                .and_then(|v| v.as_str())
                .map(|tier| tier == "anonymous");
            let mut supported_features = features(&inputs, &outputs);
            if m.get("tools").and_then(|v| v.as_bool()) == Some(true)
                && !supported_features.iter().any(|feature| feature == "tools")
            {
                supported_features.push("tools".into());
            }
            Some(Model {
                name: id.clone(),
                id,
                provider: "pollinations".into(),
                gateway: None,
                context_window: 0,
                supported_features,
                pricing: None,
                url: None,
                description: m
                    .get("description")
                    .and_then(|v| v.as_str())
                    .map(|s| s.chars().take(300).collect::<String>())
                    .filter(|s| !s.is_empty()),
                free_tier,
            })
        })
        .collect()
}

fn catalog_url(base_url: &str) -> String {
    reqwest::Url::parse(base_url)
        .map(|mut url| {
            url.set_path("/models");
            url.set_query(None);
            url.set_fragment(None);
            url.to_string()
        })
        .unwrap_or_else(|_| "https://text.pollinations.ai/models".into())
}

/// Fetch the public detailed catalog. The OpenAI-compatible `/openai/models`
/// endpoint exposes only a partial shape; the root `/models` endpoint is the
/// machine-readable catalog that identifies the anonymous tier.
pub async fn fetch_models_from_pollinations(provider: &ProviderConfig) -> Vec<Model> {
    let config = HttpConfig {
        timeout: Duration::from_secs(10),
        ..Default::default()
    };
    match get_json(&catalog_url(&provider.base_url), &config).await {
        Ok(value) => parse_models(&value),
        Err(e) => {
            tracing::error!("Failed to fetch models from Pollinations: {e}");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn derives_catalog_url_from_configured_openai_base() {
        assert_eq!(
            catalog_url("https://text.pollinations.ai/openai/v1"),
            "https://text.pollinations.ai/models"
        );
    }

    #[test]
    fn parses_anonymous_tier() {
        let models = parse_models(&json!([
            {"name":"openai-fast","description":"fast","tier":"anonymous","tools":true,"input_modalities":["text"],"output_modalities":["text"]},
            {"name":"paid","tier":"seed","input_modalities":["text","image"],"output_modalities":["text"]}
        ]));
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].free_tier, Some(true));
        assert!(models[0].supported_features.contains(&"tools".to_string()));
        assert_eq!(models[1].free_tier, Some(false));
        assert_eq!(models[1].supported_features, vec!["chat", "vision"]);
    }
}
