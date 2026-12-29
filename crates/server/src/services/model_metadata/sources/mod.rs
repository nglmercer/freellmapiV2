//! Shared bounded HTTP transport and catalog adapters. No source can set arbitrary URLs.
use super::metrics::{definition, per_million};
use super::types::*;
use chrono::Utc;
use futures::StreamExt;
use serde_json::{json, Value};
use std::{sync::OnceLock, time::Duration};
const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_OBSERVATIONS: usize = 500_000;
#[derive(Clone)]
pub struct CatalogSource(pub &'static str);
pub fn registry() -> Vec<Box<dyn ModelMetadataSource>> {
    [
        "public-index",
        "models-dev",
        "openrouter",
        "litellm",
        "huggingface",
    ]
    .into_iter()
    .map(|id| Box::new(CatalogSource(id)) as Box<dyn ModelMetadataSource>)
    .collect()
}
pub(crate) fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("freellmapi/0.1 metadata")
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(45))
            .build()
            .expect("metadata HTTP client")
    })
}
fn valid_hf_repo(repo: &str) -> bool {
    let parts: Vec<_> = repo.split('/').collect();
    parts.len() == 2
        && parts.iter().all(|part| {
            !part.is_empty()
                && part.len() <= 100
                && *part != "."
                && *part != ".."
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
        })
}
fn hf_repos() -> Vec<String> {
    crate::config::get()
        .sources
        .huggingface_metadata_repos
        .iter()
        .map(|r| r.trim())
        .filter(|r| valid_hf_repo(r))
        .take(20)
        .map(str::to_owned)
        .collect()
}
pub fn safe_url(id: &str, url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else {
        return false;
    };
    let host = match id {
        "models-dev" => "models.dev",
        "openrouter" => "openrouter.ai",
        "litellm" => "raw.githubusercontent.com",
        "huggingface" => "huggingface.co",
        _ => return false,
    };
    u.scheme() == "https"
        && u.host_str() == Some(host)
        && u.port_or_known_default() == Some(443)
        && u.username().is_empty()
        && u.password().is_none()
        && u.fragment().is_none()
        && u.query().is_none()
        && match id {
            "models-dev" => u.path() == "/api.json",
            "openrouter" => u.path() == "/api/v1/models",
            "huggingface" => u
                .path()
                .strip_prefix("/api/models/")
                .is_some_and(valid_hf_repo),
            "litellm" => u.path() == "/BerriAI/litellm/main/model_prices_and_context_window.json",
            _ => false,
        }
}
#[async_trait::async_trait]
impl ModelMetadataSource for CatalogSource {
    fn definition(&self) -> SourceDefinition {
        let (url, attribution, license, domains, ttl, enabled): (&str, &str, &str, &[&str], i64, bool) = match self.0 {
            "public-index" => ("file:public-index/data/model-index.json", "FreeLLMAPI + RemakeLive Model Index (bundled)", "MIT, CC BY 4.0 and CC0, see public-index/NOTICE.md", &["benchmarks", "performance", "pricing", "capabilities", "limits"], 86400, true),
            "models-dev" => ("https://models.dev/api.json", "Models.dev / Anomaly", "MIT", &["catalog", "capabilities", "context", "pricing"], 86400, true),
            "openrouter" => ("https://openrouter.ai/api/v1/models", "OpenRouter", "OpenRouter API terms", &["deployments", "capabilities", "context", "pricing"], 21600, true),
            "huggingface" => ("https://huggingface.co/api/models/", "Hugging Face Hub", "Hub API terms; model-specific license", &["identity", "license", "parameters"], 86400, false),
            _ => ("https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json", "LiteLLM / BerriAI", "MIT, copyright Berri AI", &["catalog", "capabilities", "pricing"], 86400, true),
        };
        SourceDefinition {
            id: self.0,
            url: if self.0 == "public-index" {
                crate::services::rankings::sources::public_index::index_path()
                    .to_string_lossy()
                    .into_owned()
            } else {
                url.into()
            },
            attribution,
            license,
            domains,
            ttl_seconds: ttl,
            default_enabled: enabled,
            configured: if self.0 == "huggingface" {
                !hf_repos().is_empty()
            } else {
                true
            },
        }
    }
    async fn fetch(&self, cache: CacheHeaders) -> Result<FetchResult, MetadataError> {
        let def = self.definition();
        if !def.configured {
            return Err(MetadataError::new("notConfigured"));
        }
        if self.0 == "public-index" {
            let path = crate::services::rankings::sources::public_index::index_path();
            let body = match tokio::fs::read_to_string(&path).await {
                Ok(body) => body,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound && using_bundled_index() => {
                    crate::services::rankings::sources::public_index::embedded_index_json()
                        .to_owned()
                }
                Err(_) => return Err(MetadataError::new("fetchFailed")),
            };
            let value: Value =
                serde_json::from_str(&body).map_err(|_| MetadataError::new("malformed"))?;
            let observations = parse(self.0, &value)?;
            return Ok(FetchResult {
                observations: Some(observations),
                cache: CacheHeaders::default(),
            });
        }
        if self.0 == "huggingface" {
            let mut observations = Vec::new();
            for repo in hf_repos() {
                let mut target = def.clone();
                target.url = format!("https://huggingface.co/api/models/{repo}");
                if !safe_url(target.id, &target.url) {
                    return Err(MetadataError::new("invalidUrl"));
                }
                let fetched = fetch_from(self, CacheHeaders::default(), target, client()).await?;
                observations.extend(fetched.observations.unwrap_or_default());
            }
            return Ok(FetchResult {
                observations: Some(observations),
                cache: CacheHeaders::default(),
            });
        }
        if !safe_url(def.id, &def.url) {
            return Err(MetadataError::new("invalidUrl"));
        }
        fetch_from(self, cache, def, client()).await
    }
}
pub(crate) fn using_bundled_index() -> bool {
    crate::services::rankings::sources::public_index::index_path()
        == crate::env::project_root().join("public-index/data/model-index.json")
}

// Private transport entry for deterministic local HTTP tests; production always validates safe_url.
async fn fetch_from(
    source: &CatalogSource,
    cache: CacheHeaders,
    def: SourceDefinition,
    http: &reqwest::Client,
) -> Result<FetchResult, MetadataError> {
    let mut all = Vec::new();
    let mut headers = CacheHeaders::default();
    for page in 1..=100 {
        let mut req = http.get(&def.url).header("Accept", "application/json");
        if page == 1 {
            if let Some(v) = &cache.etag {
                req = req.header("If-None-Match", v);
            }
            if let Some(v) = &cache.modified {
                req = req.header("If-Modified-Since", v);
            }
        }
        let resp = req
            .send()
            .await
            .map_err(|e| MetadataError::new(if e.is_timeout() { "timeout" } else { "failed" }))?;
        let status = resp.status().as_u16();
        if status == 304 && page == 1 {
            if cache.etag.is_none() && cache.modified.is_none() {
                return Err(MetadataError::new("malformed"));
            }
            return Ok(FetchResult {
                observations: None,
                cache,
            });
        }
        if !(200..300).contains(&status) {
            return Err(MetadataError {
                status: match status {
                    401 | 403 => "unauthorized",
                    429 => "rateLimited",
                    _ => "failed",
                },
                retry_after: resp
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| {
                        v.parse::<i64>().ok().or_else(|| {
                            chrono::DateTime::parse_from_rfc2822(v)
                                .ok()
                                .map(|d| (d.with_timezone(&Utc) - Utc::now()).num_seconds())
                        })
                    })
                    .map(|s| s.clamp(1, 86400)),
            });
        }
        if page == 1 {
            headers.etag = resp
                .headers()
                .get("etag")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            headers.modified = resp
                .headers()
                .get("last-modified")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
        }
        let data = read_document(resp).await?;
        let mut observations = parse(source.0, &data)?;
        if all.len() + observations.len() > MAX_OBSERVATIONS {
            return Err(MetadataError::new("payloadTooLarge"));
        }
        all.append(&mut observations);
        let more = data
            .pointer("/pagination/has_more")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| {
                data.pointer("/pagination/total_pages")
                    .and_then(Value::as_u64)
                    .is_some_and(|n| n > page)
            });
        if source.0 != "public-index" || !more {
            // One feed can name the same model twice (LiteLLM strips provider
            // prefixes, so "openai/x" and "x" collide). Keep one entry instead of
            // rejecting the whole source.
            let dropped = dedupe_identities(&mut all);
            if dropped > 0 {
                tracing::info!(
                    source = source.0,
                    dropped,
                    "duplicate metadata identities ignored"
                );
            }
            return Ok(FetchResult {
                observations: Some(all),
                cache: if page > 1 {
                    CacheHeaders::default()
                } else {
                    headers
                },
            });
        }
    }
    Err(MetadataError::new("paginationLimit"))
}

pub(crate) async fn read_document(resp: reqwest::Response) -> Result<Value, MetadataError> {
    if resp.content_length().is_some_and(|n| n > MAX_BYTES as u64) {
        return Err(MetadataError::new("payloadTooLarge"));
    }
    let mut bytes = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| MetadataError::new("failed"))?;
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err(MetadataError::new("payloadTooLarge"));
        }
        bytes.extend_from_slice(&chunk);
    }
    let data: Value =
        serde_json::from_slice(&bytes).map_err(|_| MetadataError::new("malformed"))?;
    Ok(data)
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str()?.parse().ok())
        .filter(|n| n.is_finite() && *n >= 0.0)
}
struct Builder {
    source: String,
    key: String,
    model: String,
    provider: Option<String>,
    hint: Option<String>,
    observed: Option<String>,
    version: Option<String>,
    scope: MetricScope,
    rows: Vec<MetadataObservation>,
}
impl Builder {
    fn add(&mut self, key: &str, value: MetricValue, original: Option<Value>) {
        let Some(d) = definition(key) else {
            return;
        };
        self.rows.push(MetadataObservation {
            source: self.source.clone(),
            source_model_id: self.key.clone(),
            model_id: self.model.clone(),
            provider: self.provider.clone(),
            canonical_hint: self.hint.clone(),
            metric: key.into(),
            value,
            unit: d.unit.into(),
            scope: self.scope,
            fetched_at: Utc::now(),
            observed_at: self.observed.clone(),
            benchmark_version: self.version.clone(),
            confidence: if self.source == "litellm" { 0.7 } else { 0.9 },
            verified: false,
            original_value: original,
        });
    }
    fn fields(&mut self, model: &Value, fields: &[(&str, &str, &str)]) {
        for (path, key, kind) in fields {
            let Some(v) = model.pointer(path) else {
                continue;
            };
            let val = match *kind {
                "number" => number(v).map(MetricValue::Number),
                "price" => number(v).and_then(per_million).map(MetricValue::Number),
                "bool" => v.as_bool().map(MetricValue::Boolean),
                "json" => v.as_array().map(|_| MetricValue::Json(v.clone())),
                _ => v
                    .as_str()
                    .map(|s| MetricValue::Text(s.chars().take(8192).collect())),
            };
            if let Some(val) = val {
                self.add(
                    key,
                    val,
                    (*kind == "price").then(|| json!({"value":v,"unit":"USD/token"})),
                );
            }
        }
    }
    fn modalities(&mut self, model: &Value, path: &str) {
        if let Some(inputs) = model.pointer(path).and_then(Value::as_array) {
            for (modality, key) in [
                ("image", "capability.vision"),
                ("audio", "capability.audio_input"),
                ("video", "capability.video_input"),
            ] {
                self.add(
                    key,
                    MetricValue::Boolean(inputs.iter().any(|s| s.as_str() == Some(modality))),
                    None,
                );
            }
        }
    }
}
/// Removes repeated (model, metric, version) observations, keeping the first
/// one in parse order (feed order for JSON maps). Returns how many were dropped.
pub fn dedupe_identities(observations: &mut Vec<MetadataObservation>) -> usize {
    let mut seen = std::collections::HashSet::new();
    let before = observations.len();
    observations.retain(|o| {
        seen.insert((
            o.source_model_id.clone(),
            o.metric.clone(),
            o.benchmark_version.clone(),
        ))
    });
    before - observations.len()
}

pub fn parse(source: &str, data: &Value) -> Result<Vec<MetadataObservation>, MetadataError> {
    let mut result = Vec::new();
    let mut add = |provider: Option<&str>, id: &str, m: &Value| -> Result<(), MetadataError> {
        if !m.is_object() || id.is_empty() {
            return Err(MetadataError::new("malformed"));
        }
        let mut b = Builder {
            source: source.into(),
            key: provider
                .map(|p| format!("{p}/{id}"))
                .unwrap_or_else(|| id.into()),
            model: id.into(),
            provider: provider.map(str::to_owned),
            hint: m
                .get("canonical_model_id")
                .and_then(Value::as_str)
                .map(str::to_owned),
            observed: m
                .get("last_updated")
                .or_else(|| m.get("updated_at"))
                .and_then(Value::as_str)
                .map(str::to_owned),
            version: data
                .get("intelligence_index_version")
                .or_else(|| data.get("benchmark_version"))
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string())
                }),
            scope: if matches!(source, "public-index" | "huggingface") {
                MetricScope::CanonicalModel
            } else {
                MetricScope::ProviderDeployment
            },
            rows: Vec::new(),
        };
        b.fields(
            m,
            &[
                ("/name", "identity.name", "text"),
                ("/description", "identity.description", "text"),
                ("/family", "identity.family", "text"),
                ("/release_date", "identity.release_date", "text"),
                ("/open_weights", "identity.open_weights", "bool"),
            ],
        );
        match source {
            "huggingface" => {
                b.fields(
                    m,
                    &[
                        ("/id", "identity.huggingface", "text"),
                        ("/cardData/license", "identity.license", "text"),
                        ("/config/model_type", "identity.architecture", "text"),
                        ("/safetensors/total", "identity.parameters", "number"),
                    ],
                );
            }
            "models-dev" => {
                b.fields(
                    m,
                    &[
                        ("/limit/context", "context.total", "number"),
                        ("/limit/input", "context.input", "number"),
                        ("/limit/output", "context.output", "number"),
                        ("/cost/input", "price.input", "number"),
                        ("/cost/output", "price.output", "number"),
                        ("/cost/cache_read", "price.cached_input", "number"),
                        ("/tool_call", "capability.tools", "bool"),
                        ("/reasoning", "capability.reasoning", "bool"),
                        ("/structured_output", "capability.structured_output", "bool"),
                        ("/modalities/input", "modalities.input", "json"),
                        ("/modalities/output", "modalities.output", "json"),
                    ],
                );
                b.modalities(m, "/modalities/input");
            }
            "openrouter" => {
                b.fields(
                    m,
                    &[
                        ("/context_length", "context.total", "number"),
                        (
                            "/top_provider/max_completion_tokens",
                            "context.output",
                            "number",
                        ),
                        ("/pricing/prompt", "price.input", "price"),
                        ("/pricing/completion", "price.output", "price"),
                        ("/pricing/input_cache_read", "price.cached_input", "price"),
                        ("/architecture/input_modalities", "modalities.input", "json"),
                        (
                            "/architecture/output_modalities",
                            "modalities.output",
                            "json",
                        ),
                        ("/supported_parameters", "parameters.supported", "json"),
                    ],
                );
                b.modalities(m, "/architecture/input_modalities");
                if let Some(params) = m.get("supported_parameters").and_then(Value::as_array) {
                    for (param, metric) in [
                        ("tools", "capability.tools"),
                        ("structured_outputs", "capability.structured_output"),
                        ("reasoning", "capability.reasoning"),
                    ] {
                        b.add(
                            metric,
                            MetricValue::Boolean(params.iter().any(|p| p.as_str() == Some(param))),
                            None,
                        );
                    }
                }
                if let (Some(i), Some(o)) = (
                    m.pointer("/pricing/prompt").and_then(number),
                    m.pointer("/pricing/completion").and_then(number),
                ) {
                    b.add(
                        "availability.free",
                        MetricValue::Boolean(i == 0.0 && o == 0.0),
                        None,
                    );
                }
            }
            "litellm" => b.fields(
                m,
                &[
                    ("/max_input_tokens", "context.input", "number"),
                    ("/max_output_tokens", "context.output", "number"),
                    ("/input_cost_per_token", "price.input", "price"),
                    ("/output_cost_per_token", "price.output", "price"),
                    (
                        "/cache_read_input_token_cost",
                        "price.cached_input",
                        "price",
                    ),
                    ("/supports_function_calling", "capability.tools", "bool"),
                    (
                        "/supports_response_schema",
                        "capability.structured_output",
                        "bool",
                    ),
                    ("/supports_reasoning", "capability.reasoning", "bool"),
                    ("/supports_vision", "capability.vision", "bool"),
                ],
            ),
            "public-index" => {
                // Handled at the top-level parse() for the full document.
                return Err(MetadataError::new("unknownSource"));
            }
            _ => return Err(MetadataError::new("unknownSource")),
        }
        result.extend(b.rows);
        Ok(())
    };
    match source {
        "public-index" => {
            let models = data
                .get("models")
                .and_then(Value::as_array)
                .ok_or_else(|| MetadataError::new("malformed"))?;
            for model in models {
                let canonical = model
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| MetadataError::new("malformed"))?;
                let observed = model
                    .get("lastVerified")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                let version = data
                    .get("version")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                // Model-wide quality/performance once per canonical id.
                let mut canonical_builder = Builder {
                    source: "public-index".into(),
                    key: canonical.to_owned(),
                    model: canonical.to_owned(),
                    provider: None,
                    hint: Some(canonical.to_owned()),
                    observed: observed.clone(),
                    version: version.clone(),
                    scope: MetricScope::CanonicalModel,
                    rows: Vec::new(),
                };
                if let Some(n) = model.pointer("/quality/intelligenceScore").and_then(number) {
                    canonical_builder.add(
                        "benchmark.public.intelligence",
                        MetricValue::Number(n),
                        None,
                    );
                }
                if let Some(n) = model.pointer("/quality/codingScore").and_then(number) {
                    canonical_builder.add("benchmark.public.coding", MetricValue::Number(n), None);
                }
                if let Some(n) = model.pointer("/quality/agenticScore").and_then(number) {
                    canonical_builder.add("benchmark.public.agentic", MetricValue::Number(n), None);
                }
                if let Some(n) = model
                    .pointer("/performance/outputTokensPerSec")
                    .and_then(number)
                {
                    canonical_builder.add("performance.output_tps", MetricValue::Number(n), None);
                }
                if let Some(n) = model.pointer("/performance/ttftMs").and_then(number) {
                    canonical_builder.add("performance.ttft_ms", MetricValue::Number(n), None);
                }
                result.extend(canonical_builder.rows);

                let deployments = model
                    .get("deployments")
                    .and_then(Value::as_array)
                    .ok_or_else(|| MetadataError::new("malformed"))?;
                for deployment in deployments {
                    let platform = deployment
                        .get("platform")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown");
                    let model_id = deployment
                        .get("modelId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| MetadataError::new("malformed"))?;
                    let mut b = Builder {
                        source: "public-index".into(),
                        key: format!("{canonical}::{platform}::{model_id}"),
                        model: model_id.into(),
                        provider: Some(platform.to_owned()),
                        hint: Some(canonical.to_owned()),
                        observed: observed.clone(),
                        version: version.clone(),
                        scope: MetricScope::ProviderDeployment,
                        rows: Vec::new(),
                    };
                    if let Some(n) = deployment.get("contextWindow").and_then(number) {
                        b.add("context.total", MetricValue::Number(n), None);
                    }
                    if let Some(n) = deployment
                        .get("maxOutput")
                        .and_then(Value::as_f64)
                        .filter(|n| *n > 0.0 && n.fract() == 0.0)
                    {
                        b.add("context.output", MetricValue::Number(n), None);
                    }
                    if let Some(caps) = deployment.get("capabilities").and_then(Value::as_object) {
                        for (name, flag) in [
                            ("tools", "capability.tools"),
                            ("vision", "capability.vision"),
                            ("reasoning", "capability.reasoning"),
                            ("jsonSchema", "capability.structured_output"),
                            ("audio", "capability.audio"),
                            ("embeddings", "capability.embeddings"),
                            ("imageGen", "capability.image_gen"),
                        ] {
                            if let Some(v) = caps.get(name).and_then(Value::as_bool) {
                                b.add(flag, MetricValue::Boolean(v), None);
                            }
                        }
                    }
                    if let Some(pricing) = deployment.get("pricing") {
                        if let Some(n) = pricing.get("inputPerMillionUsd").and_then(number) {
                            b.add("price.input", MetricValue::Number(n), None);
                        }
                        if let Some(n) = pricing.get("outputPerMillionUsd").and_then(number) {
                            b.add("price.output", MetricValue::Number(n), None);
                        }
                    }
                    if let Some(free) = deployment.get("freeTier").and_then(Value::as_bool) {
                        b.add("availability.free", MetricValue::Boolean(free), None);
                    }
                    result.extend(b.rows);
                }
            }
        }
        "huggingface" => {
            let id = data
                .get("id")
                .and_then(Value::as_str)
                .filter(|id| valid_hf_repo(id))
                .ok_or_else(|| MetadataError::new("malformed"))?;
            add(None, id, data)?;
        }
        "models-dev" => {
            for (provider, p) in data
                .as_object()
                .ok_or_else(|| MetadataError::new("malformed"))?
            {
                let models = p
                    .get("models")
                    .and_then(Value::as_object)
                    .ok_or_else(|| MetadataError::new("malformed"))?;
                for (id, m) in models {
                    add(Some(provider), id, m)?;
                }
            }
        }
        "litellm" => {
            for (id, m) in data
                .as_object()
                .ok_or_else(|| MetadataError::new("malformed"))?
            {
                if id == "sample_spec" {
                    continue;
                }
                let provider = m.get("litellm_provider").and_then(Value::as_str);
                let model = provider
                    .and_then(|p| id.strip_prefix(&format!("{p}/")))
                    .unwrap_or(id);
                add(provider, model, m)?;
            }
        }
        _ => {
            for m in data
                .get("data")
                .and_then(Value::as_array)
                .ok_or_else(|| MetadataError::new("malformed"))?
            {
                let id = m
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| MetadataError::new("malformed"))?;
                add((source == "openrouter").then_some("openrouter"), id, m)?;
            }
        }
    }
    if result.len() > MAX_OBSERVATIONS {
        return Err(MetadataError::new("payloadTooLarge"));
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_false_and_missing() {
        let rows=parse("models-dev", &json!({"groq":{"models":{"model-preview":{"tool_call":false,"limit":{"context":1000},"cost":{"input":0}}}}})).unwrap();
        assert!(rows
            .iter()
            .any(|o| o.metric == "capability.tools" && o.value == MetricValue::Boolean(false)));
        assert!(!rows.iter().any(|o| o.metric == "capability.reasoning"));
        assert!(rows.iter().all(|o| o.model_id == "model-preview"));
    }
    #[test]
    fn converts_litellm_prices() {
        let rows = parse(
            "litellm",
            &json!({"m":{"litellm_provider":"groq","input_cost_per_token":0.000003}}),
        )
        .unwrap();
        assert_eq!(rows[0].value, MetricValue::Number(3.0));
    }
    #[test]
    fn malformed_is_not_empty_success() {
        assert!(parse("models-dev", &json!({"groq":{}})).is_err());
        assert!(parse("openrouter", &json!({})).is_err());
    }
    #[test]
    fn rejects_ssrf_and_redirect_targets() {
        for url in [
            "http://models.dev/api.json",
            "https://127.0.0.1/api.json",
            "https://models.dev@localhost/api.json",
            "https://models.dev/api.json?token=secret",
        ] {
            assert!(!safe_url("models-dev", url));
        }
        assert!(safe_url("models-dev", "https://models.dev/api.json"));
    }
}

#[cfg(test)]
mod http_tests {
    use super::*;
    use axum::{
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::get,
        Router,
    };
    async fn mock(status: u16, body: &'static str) -> (String, tokio::task::JoinHandle<()>) {
        let app = Router::new().route(
            "/",
            get(move |headers: HeaderMap| async move {
                if status == 304 {
                    assert_eq!(headers.get("if-none-match").unwrap(), "fixture-etag");
                }
                (
                    StatusCode::from_u16(status).unwrap(),
                    [("retry-after", "120"), ("etag", "fixture-etag")],
                    body,
                )
                    .into_response()
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        (format!("http://{addr}/"), handle)
    }
    #[tokio::test]
    async fn handles_http_errors_without_payload_or_url_leaks() {
        for (status, expected) in [
            (401, "unauthorized"),
            (403, "unauthorized"),
            (429, "rateLimited"),
            (500, "failed"),
            (302, "failed"),
        ] {
            let (url, task) = mock(status, "private-api-key-must-not-appear").await;
            let source = CatalogSource("models-dev");
            let mut def = source.definition();
            def.url = url;
            let http = reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap();
            let Err(error) = fetch_from(&source, CacheHeaders::default(), def, &http).await else {
                panic!("must reject status");
            };
            assert_eq!(error.status, expected);
            assert!(!error.to_string().contains("private"));
            if status == 429 {
                assert_eq!(error.retry_after, Some(120));
            }
            task.abort();
        }
    }
    #[tokio::test]
    async fn handles_conditional_cache_and_malformed_json() {
        let (url, task) = mock(304, "").await;
        let source = CatalogSource("models-dev");
        let mut def = source.definition();
        def.url = url;
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let result = fetch_from(
            &source,
            CacheHeaders {
                etag: Some("fixture-etag".into()),
                modified: None,
            },
            def,
            &http,
        )
        .await
        .unwrap();
        assert!(result.observations.is_none());
        task.abort();
        let (url, task) = mock(200, "not-json").await;
        let mut def = source.definition();
        def.url = url;
        let Err(error) = fetch_from(&source, CacheHeaders::default(), def, &http).await else {
            panic!("must reject malformed JSON")
        };
        assert_eq!(error.status, "malformed");
        task.abort();
    }
    #[tokio::test]
    async fn timeout_is_reported_without_upstream_body() {
        let app = Router::new().route(
            "/",
            get(|| async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                "{}"
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let source = CatalogSource("models-dev");
        let mut def = source.definition();
        def.url = format!("http://{addr}/");
        let http = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_millis(10))
            .build()
            .unwrap();
        let Err(error) = fetch_from(&source, CacheHeaders::default(), def, &http).await else {
            panic!("expected timeout")
        };
        assert_eq!(error.status, "timeout");
        task.abort();
    }
}

#[cfg(test)]
mod dedupe_tests {
    use super::*;

    #[test]
    fn litellm_prefix_collisions_keep_the_first_entry() {
        // Both entries are provider "openai" and strip to the same model id.
        let data = serde_json::json!({
            "openai/gpt-x": { "litellm_provider": "openai", "max_input_tokens": 1000 },
            "gpt-x": { "litellm_provider": "openai", "max_input_tokens": 2000 },
            "other": { "litellm_provider": "openai", "max_input_tokens": 3000 },
        });
        let mut rows = parse("litellm", &data).expect("parse");
        let total = rows.len();
        let dropped = dedupe_identities(&mut rows);
        assert!(dropped > 0, "the two gpt-x entries must collide");
        assert_eq!(rows.len() + dropped, total);
        let gpt_x: Vec<_> = rows
            .iter()
            .filter(|o| o.source_model_id.ends_with("gpt-x") && o.metric == "context.input")
            .collect();
        assert_eq!(gpt_x.len(), 1, "one observation per identity");
        assert!(matches!(
            gpt_x[0].value,
            MetricValue::Number(v) if v == 1000.0 || v == 2000.0
        ));
    }
}
