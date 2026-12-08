//! Public API provider dispatch and fetch helpers.

pub mod cohere;
pub mod google;
pub mod groq;
pub mod kilo;
pub mod llm7;
pub mod mistral;
pub mod pollinations;
pub mod providers;
pub mod together;

use crate::config;
use crate::scraper::scrape_all_providers;
use crate::types::{
    FetchParams, GetModelsOptions, GetModelsOutcome, Model, ProviderConfig, ProviderType,
};
use crate::utils::cache::{cache_get, cache_set, get_cache_path, ONE_HOUR};
use futures::future::join_all;
use providers::fetch_by_provider;
use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

// Two-level cache: in-memory (5-minute TTL) plus disk (one hour).
const FIVE_MINUTES: i64 = 300_000;

type MemEntry = (Vec<Model>, i64);

// A provider that exceeds the aggregate timeout contributes nothing rather
// than blocking the rest of the catalog.
const PROVIDER_TIMEOUT: Duration = Duration::from_secs(20);

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn mem_cache() -> &'static Mutex<std::collections::HashMap<String, MemEntry>> {
    static CACHE: OnceLock<Mutex<std::collections::HashMap<String, MemEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

fn get_mem_cached(key: &str) -> Option<Vec<Model>> {
    let mut cache = mem_cache().lock().unwrap();
    let entry = cache.get(key)?;
    let now = now_ms();
    if now - entry.1 > FIVE_MINUTES || entry.0.is_empty() {
        cache.remove(key);
        return None;
    }
    Some(entry.0.clone())
}

fn set_mem_cache(key: &str, data: Vec<Model>) {
    if let Ok(mut cache) = mem_cache().lock() {
        cache.insert(key.to_string(), (data, now_ms()));
    }
}

/// Build a stable cache key from the provider and serialized parameters.
fn get_cache_key(provider: &str, params: &FetchParams<'_>) -> String {
    let json = serde_json::to_string(params).unwrap_or_else(|_| "{}".into());
    format!("models:{provider}:{json}")
}

fn sort_providers_by_free_tier(mut providers: Vec<ProviderConfig>) -> Vec<ProviderConfig> {
    providers.sort_by(|a, b| {
        let a_score = if a.free_tier && a.api_key.is_some() {
            0
        } else if a.free_tier {
            1
        } else {
            2
        };
        let b_score = if b.free_tier && b.api_key.is_some() {
            0
        } else if b.free_tier {
            1
        } else {
            2
        };
        a_score.cmp(&b_score).then(a.priority.cmp(&b.priority))
    });
    providers
}

/// Merge a duplicate model id into the existing catalog entry.
///
/// Populated optional fields on `incoming` fill missing values on `existing`;
/// when both sides are populated the later provider wins per field, except
/// `freeTier`, where positive free-tier evidence is sticky, and `provider`,
/// where the first deployment provenance is preserved. Zero/empty scalar
/// values are treated as absent so a fallback cannot erase known metadata.
pub fn merge_model_fields(existing: &mut Model, incoming: Model) {
    if !incoming.name.is_empty() {
        existing.name = incoming.name;
    }
    // Keep the first provider as deployment provenance. The aggregate merge
    // combines model metadata, but it must not reassign a row to a different
    // inference provider merely because a later gateway catalogs the same
    // upstream model id.
    if incoming.context_window != 0 {
        existing.context_window = incoming.context_window;
    }
    for feature in incoming.supported_features {
        if !existing.supported_features.contains(&feature) {
            existing.supported_features.push(feature);
        }
    }

    fn merge_option<T>(existing: &mut Option<T>, incoming: Option<T>) {
        if incoming.is_some() {
            *existing = incoming;
        }
    }
    merge_option(&mut existing.gateway, incoming.gateway);
    merge_option(&mut existing.pricing, incoming.pricing);
    merge_option(&mut existing.url, incoming.url);
    merge_option(&mut existing.description, incoming.description);

    existing.free_tier = match (existing.free_tier, incoming.free_tier) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (current, incoming @ Some(_)) => incoming.or(current),
        (current, None) => current,
    };
}

/// Search predicate shared by `fetch_models` and the final `get_models`
/// filter: case-insensitive substring match on name/description/id.
fn matches_search(m: &Model, q: &str) -> bool {
    m.name.to_lowercase().contains(q)
        || m.description
            .as_ref()
            .map(|d| d.to_lowercase().contains(q))
            .unwrap_or(false)
        || m.id.to_lowercase().contains(q)
}

async fn fetch_models(provider: &str, params: &FetchParams<'_>) -> Vec<Model> {
    let key = get_cache_key(provider, params);

    // 1. Try memory cache
    if let Some(mem_result) = get_mem_cached(&key) {
        return mem_result;
    }

    // 2. Try disk cache
    if let Some(disk_result) = cache_get::<Vec<Model>>(&key) {
        if disk_result.is_empty() {
            let _ = std::fs::remove_file(get_cache_path(&key));
        } else {
            set_mem_cache(&key, disk_result.clone());
            return disk_result;
        }
    }

    // 3. Fetch from provider
    let mut models: Vec<Model> = Vec::new();
    let provider_config = config::providers().into_iter().find(|p| p.name == provider);

    if let Some(ref cfg) = provider_config {
        if let Some(mods) = fetch_by_provider(provider, cfg).await {
            models = mods;
        }
    }

    if models.is_empty() {
        if let Some(ref cfg) = provider_config {
            if cfg.supports_scraping {
                let scraper_results = scrape_all_providers(std::slice::from_ref(cfg)).await;
                for result in scraper_results {
                    if result.success && !result.models.is_empty() {
                        models.extend(result.models);
                    }
                }
            }
        }
    }

    // Apply filters
    if let Some(q) = &params.search {
        let q = q.to_lowercase();
        models.retain(|m| matches_search(m, &q));
    }
    if let Some(limit) = params.limit {
        if limit > 0 {
            models.truncate(limit);
        }
    }
    if let Some(offset) = params.offset {
        if offset > 0 && !models.is_empty() {
            let offset = offset.min(models.len());
            models.drain(0..offset);
        }
    }

    // Empty responses usually mean a transient provider/catalog failure. Do
    // not cache them as authoritative empty catalogs; otherwise a brief outage
    // would hide previously discovered models until the cache expired.
    if !models.is_empty() {
        set_mem_cache(&key, models.clone());
        cache_set(&key, &models, ONE_HOUR);
    }

    models
}

async fn fetch_sorted_provider_results(
    sorted: &[ProviderConfig],
    search: Option<&str>,
) -> Vec<Option<Vec<Model>>> {
    join_all(sorted.iter().map(|p| {
        let params = FetchParams {
            search,
            limit: None,
            offset: None,
        };
        async move {
            tokio::time::timeout(PROVIDER_TIMEOUT, fetch_models(&p.name, &params))
                .await
                .ok()
        }
    }))
    .await
}

/// Main model-discovery entry point.
pub async fn get_models(options: GetModelsOptions) -> Vec<Model> {
    get_models_with_status(options).await.models
}

/// Model discovery with per-provider completion status. A provider omitted
/// from `completed_providers` timed out or returned no rows, so it is not
/// evidence that its previously discovered catalog is empty.
pub async fn get_models_with_status(options: GetModelsOptions) -> GetModelsOutcome {
    let provider = options.provider;
    let gateway = options.gateway;
    let search = options.search;
    let free = options.free;
    let exclude_list: Vec<String> = options.exclude;
    let limit = options.limit.unwrap_or(100);
    let offset = options.offset.unwrap_or(0);

    if let Some(provider) = provider {
        if exclude_list.iter().any(|e| e == &provider) {
            return GetModelsOutcome::default();
        }
        let params = FetchParams {
            search: search.as_deref(),
            limit: None,
            offset: None,
        };
        let mut models = fetch_models(&provider, &params).await;
        if free == Some(true) {
            models.retain(|m| m.free_tier == Some(true));
        }
        if offset > 0 && !models.is_empty() {
            let offset = offset.min(models.len());
            models.drain(0..offset);
        }
        if limit > 0 {
            models.truncate(limit);
        }
        return GetModelsOutcome {
            models,
            completed_providers: vec![provider],
        };
    }

    if let Some(gateway) = gateway {
        if exclude_list.iter().any(|e| e == &gateway) {
            return GetModelsOutcome::default();
        }
        let gw = config::providers()
            .into_iter()
            .find(|p| p.name == gateway && p.type_ == ProviderType::Gateway);
        let Some(gw) = gw else {
            return GetModelsOutcome::default();
        };
        let params = FetchParams {
            search: search.as_deref(),
            limit: None,
            offset: None,
        };
        let mut models = fetch_models(&gw.name, &params).await;
        if free == Some(true) {
            models.retain(|m| m.free_tier == Some(true));
        }
        if offset > 0 && !models.is_empty() {
            let offset = offset.min(models.len());
            models.drain(0..offset);
        }
        if limit > 0 {
            models.truncate(limit);
        }
        return GetModelsOutcome {
            models,
            completed_providers: vec![gw.name],
        };
    }

    // All providers: fetch complete catalogs concurrently, then merge in the
    // sorted provider order so provider precedence remains deterministic.
    // Limit/offset are aggregate pagination inputs; applying them inside each
    // provider first would drop rows before cross-provider deduplication.
    let sorted: Vec<_> = sort_providers_by_free_tier(config::providers())
        .into_iter()
        .filter(|p| !exclude_list.iter().any(|e| e == &p.name))
        .collect();
    let results = fetch_sorted_provider_results(&sorted, search.as_deref()).await;

    let mut all_models: Vec<Model> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut completed_providers = Vec::new();
    for (provider, models) in sorted.iter().zip(results) {
        let Some(models) = models else {
            tracing::warn!(provider = %provider.name, "provider model fetch timed out");
            continue;
        };
        if models.is_empty() {
            tracing::warn!(provider = %provider.name, "provider model fetch returned no rows");
            continue;
        }
        completed_providers.push(provider.name.clone());
        for m in models {
            if seen_ids.contains(&m.id) {
                if let Some(existing) = all_models.iter_mut().find(|x| x.id == m.id) {
                    merge_model_fields(existing, m);
                }
            } else {
                seen_ids.insert(m.id.clone());
                all_models.push(m);
            }
        }
    }

    let mut models = all_models;

    if let Some(q) = &search {
        let q = q.to_lowercase();
        models.retain(|m| matches_search(m, &q));
    }

    if free == Some(true) {
        models.retain(|m| m.free_tier == Some(true));
    }

    if offset > 0 && !models.is_empty() {
        let offset = offset.min(models.len());
        models.drain(0..offset);
    }
    if limit > 0 {
        models.truncate(limit);
    }

    GetModelsOutcome {
        models,
        completed_providers,
    }
}

/// Fetch every provider catalog without cross-provider deduplication.
///
/// This is the deployment-oriented view used by the proxy server: identical
/// upstream model ids remain separate rows for each inference provider so
/// routing cannot send a request to the wrong gateway. `get_models` remains
/// the deduplicated public model index.
pub async fn get_deployment_models_with_status(options: GetModelsOptions) -> GetModelsOutcome {
    if options.provider.is_some() || options.gateway.is_some() {
        return get_models_with_status(options).await;
    }

    let search = options.search;
    let free = options.free;
    let exclude_list: Vec<String> = options.exclude;
    let limit = options.limit;
    let offset = options.offset.unwrap_or(0);
    let sorted: Vec<_> = sort_providers_by_free_tier(config::providers())
        .into_iter()
        .filter(|p| !exclude_list.iter().any(|e| e == &p.name))
        .collect();
    // Fetch complete provider catalogs here. Unlike the public aggregate
    // index, limit/offset are pagination over the flattened deployment view;
    // applying them inside each provider first would discard unique models
    // merely because earlier providers have overlapping ids.
    let results = fetch_sorted_provider_results(&sorted, search.as_deref()).await;

    let mut all_models = Vec::new();
    let mut completed_providers = Vec::new();
    for (provider, models) in sorted.iter().zip(results) {
        let Some(models) = models else {
            tracing::warn!(provider = %provider.name, "provider model fetch timed out");
            continue;
        };
        if models.is_empty() {
            tracing::warn!(provider = %provider.name, "provider model fetch returned no rows");
            continue;
        }
        completed_providers.push(provider.name.clone());
        all_models.extend(models);
    }

    if free == Some(true) {
        all_models.retain(|m| m.free_tier == Some(true));
    }
    if offset > 0 && !all_models.is_empty() {
        let offset = offset.min(all_models.len());
        all_models.drain(0..offset);
    }
    if let Some(limit) = limit.filter(|limit| *limit > 0) {
        all_models.truncate(limit);
    }

    GetModelsOutcome {
        models: all_models,
        completed_providers,
    }
}

/// Return every registered provider without serializing API keys.
pub async fn get_providers() -> Vec<ProviderConfig> {
    config::providers()
        .into_iter()
        .map(|mut p| {
            p.api_key = None;
            p
        })
        .collect()
}

pub use crate::utils::cache::clear_cache;
