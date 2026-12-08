//! Kilo public gateway catalog loader.
//!
//! This is a machine-readable OpenAI-compatible catalog rather than HTML
//! scraping. It stays in the scraper fallback path for compatibility with the
//! provider registry.

use super::ScraperResult;
use crate::api::kilo::parse_gateway_models;
use crate::types::ProviderConfig;
use crate::utils::http::{get_json, HttpConfig};
use std::time::Duration;

/// Load the same public gateway catalog used for inference. The gateway
/// catalog is authoritative for routable model IDs and anonymous/free status;
/// the marketing catalog can lag behind it and omit router models such as
/// `kilo-auto/free`.
pub async fn scrape_kilo(config: ProviderConfig) -> ScraperResult {
    let http_config = HttpConfig {
        timeout: Duration::from_secs(15),
        ..Default::default()
    };
    let url = format!("{}/models", config.base_url.trim_end_matches('/'));
    match get_json(&url, &http_config).await {
        Ok(value) => {
            let models = parse_gateway_models(&value);
            if models.is_empty() {
                ScraperResult::err("Unexpected Kilo gateway catalog response")
            } else {
                ScraperResult::ok(models)
            }
        }
        Err(e) => ScraperResult::err(e.to_string()),
    }
}
