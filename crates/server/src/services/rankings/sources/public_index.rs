//! Public agent-maintained model index.
//!
//! Reads `public-index/data/model-index.json` (or `sources.public_model_index`)
//! and projects quality/speed into the legacy ranking enrichment pipeline.
//! No API key or network access is required.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::services::rankings::types::{
    ExternalBenchmark, RankingError, RankingSource, RankingSourceProvider,
};

const DEFAULT_RELATIVE: &str = "public-index/data/model-index.json";

/// Compiled-in copy of the repository seed index so packaged binaries still
/// enrich rankings when `public-index/` was not copied next to the executable.
const EMBEDDED_INDEX: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../public-index/data/model-index.json"
));

#[derive(Debug, Deserialize)]
struct IndexFile {
    models: Vec<IndexModel>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexModel {
    id: String,
    display_name: Option<String>,
    last_verified: Option<String>,
    quality: Option<IndexQuality>,
    performance: Option<IndexPerformance>,
    deployments: Vec<IndexDeployment>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct IndexQuality {
    intelligence_score: Option<f64>,
    #[allow(dead_code)]
    coding_score: Option<f64>,
    #[allow(dead_code)]
    agentic_score: Option<f64>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct IndexPerformance {
    output_tokens_per_sec: Option<f64>,
    #[allow(dead_code)]
    ttft_ms: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IndexDeployment {
    platform: String,
    model_id: String,
}

fn finite_metric(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite() && *value >= 0.0)
}

/// Resolve the on-disk path for the public model index.
pub fn index_path() -> PathBuf {
    if let Some(configured) = crate::config::get()
        .sources
        .public_model_index
        .as_ref()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
    {
        let path = PathBuf::from(configured);
        if path.is_absolute() {
            return path;
        }
        return crate::env::project_root().join(path);
    }
    crate::env::project_root().join(DEFAULT_RELATIVE)
}

/// Parse a public index document into ranking benchmarks (one per deployment).
pub fn parse_public_index(
    body: &str,
    fetched_at: DateTime<Utc>,
) -> Result<Vec<ExternalBenchmark>, RankingError> {
    let file: IndexFile = serde_json::from_str(body).map_err(|error| {
        RankingError::InvalidResponse(format!("public model index JSON: {error}"))
    })?;

    let mut benchmarks = Vec::new();
    for model in file.models {
        let intelligence_score = finite_metric(model.quality.and_then(|q| q.intelligence_score));
        let speed_tokens_per_sec =
            finite_metric(model.performance.and_then(|p| p.output_tokens_per_sec));
        let raw_updated_at = model.last_verified.clone();
        let display = model
            .display_name
            .clone()
            .unwrap_or_else(|| model.id.clone());

        if model.deployments.is_empty() {
            benchmarks.push(ExternalBenchmark {
                source_id: model.id.clone(),
                source_slug: Some(display),
                intelligence_score,
                speed_tokens_per_sec,
                fetched_at,
                raw_updated_at: raw_updated_at.clone(),
            });
            continue;
        }

        for deployment in model.deployments {
            // Prefer provider model ids for matching; keep canonical id as source_id.
            let slug = if deployment.model_id.contains('/') {
                deployment.model_id.clone()
            } else {
                format!("{}/{}", deployment.platform, deployment.model_id)
            };
            benchmarks.push(ExternalBenchmark {
                source_id: format!(
                    "{}::{}::{}",
                    model.id, deployment.platform, deployment.model_id
                ),
                source_slug: Some(slug),
                intelligence_score,
                speed_tokens_per_sec,
                fetched_at,
                raw_updated_at: raw_updated_at.clone(),
            });
            // Also emit a bare model-id slug for matchers that ignore the platform prefix.
            benchmarks.push(ExternalBenchmark {
                source_id: format!("{}#{}", model.id, deployment.model_id),
                source_slug: Some(deployment.model_id),
                intelligence_score,
                speed_tokens_per_sec,
                fetched_at,
                raw_updated_at: raw_updated_at.clone(),
            });
        }
    }
    Ok(benchmarks)
}

pub fn load_from_path(path: &Path) -> Result<Vec<ExternalBenchmark>, RankingError> {
    match std::fs::read_to_string(path) {
        Ok(body) => parse_public_index(&body, Utc::now()),
        Err(error) => {
            tracing::warn!(
                path = %path.display(),
                %error,
                "public model index missing on disk; using embedded fallback"
            );
            parse_public_index(EMBEDDED_INDEX, Utc::now())
        }
    }
}

/// Returns the embedded seed document (for tests and packaged fallbacks).
pub fn embedded_index_json() -> &'static str {
    EMBEDDED_INDEX
}

#[derive(Clone, Debug, Default)]
pub struct PublicIndexProvider {
    path: PathBuf,
}

impl PublicIndexProvider {
    pub fn from_env() -> Self {
        Self { path: index_path() }
    }

    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

#[async_trait::async_trait]
impl RankingSourceProvider for PublicIndexProvider {
    fn name(&self) -> &'static str {
        "public-index"
    }

    async fn fetch(&self) -> Result<Vec<ExternalBenchmark>, RankingError> {
        let path = self.path.clone();
        tokio::task::spawn_blocking(move || load_from_path(&path))
            .await
            .map_err(|error| RankingError::Http(format!("public index join: {error}")))?
    }
}

pub const PUBLIC_INDEX_SOURCE: RankingSource = RankingSource {
    name: "public-index",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_seed_shape() {
        let body = r#"{
          "version":"1.0.0",
          "generatedAt":"2026-04-28T00:00:00Z",
          "generator":"agent",
          "models":[{
            "id":"llama-3.3-70b",
            "displayName":"Llama 3.3 70B",
            "lastVerified":"2026-04-28T00:00:00Z",
            "quality":{"intelligenceScore":44.8},
            "performance":{"outputTokensPerSec":280.0},
            "deployments":[{"platform":"groq","modelId":"llama-3.3-70b-versatile","freeTier":true,"capabilities":{"chat":true}}]
          }]
        }"#;
        let rows = parse_public_index(body, Utc::now()).unwrap();
        assert!(rows.len() >= 2);
        assert!(rows
            .iter()
            .any(|r| r.source_slug.as_deref() == Some("llama-3.3-70b-versatile")));
        assert_eq!(rows[0].intelligence_score, Some(44.8));
        assert_eq!(rows[0].speed_tokens_per_sec, Some(280.0));
    }
}
