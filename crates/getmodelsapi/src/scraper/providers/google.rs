//! Google scraper.

use super::ScraperResult;
use crate::types::{Model, ProviderConfig};
use crate::utils::http::{get_json, get_text, HttpConfig};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

#[derive(Debug, Clone)]
struct CardData {
    id: String,
    raw_id: String,
    name: String,
    description: Option<String>,
    context_window: i64,
    details: String,
}

fn strip_first(s: &str, pat: &str) -> String {
    if let Some(rest) = s.strip_prefix(pat) {
        rest.to_string()
    } else {
        s.to_string()
    }
}

fn regex_replace(s: &str, pat: &str, to: &str) -> String {
    let re = Regex::new(pat).unwrap();
    if let Some(m) = re.find(s) {
        let mut out = s.to_string();
        out.replace_range(m.start()..m.end(), to);
        out
    } else {
        s.to_string()
    }
}

fn template_attrs(raw: &str) -> HashMap<String, String> {
    Regex::new(r#"([A-Za-z_-]+)="([^"]*)""#)
        .unwrap()
        .captures_iter(raw)
        .map(|caps| (caps[1].to_string(), caps[2].to_string()))
        .collect()
}

/// Extract cards from the documentation's machine-readable Markdown source.
/// The page itself is now a JavaScript application, but Google exposes the
/// same content at `docs/models.md` explicitly for coding agents.
fn extract_cards(markdown: &str) -> Vec<CardData> {
    let mut cards: Vec<CardData> = Vec::new();

    // Current-generation detailed cards carry inline model specs.
    let detailed =
        Regex::new(r#"(?s)\{% card\s+([^%]*variant="model-card"[^%]*)%\}(.*?)\{% /card %\}"#)
            .unwrap();
    let model_code = Regex::new(r"\*Model code\* \*\*([^*]+)\*\*").unwrap();
    for caps in detailed.captures_iter(markdown) {
        let attrs = template_attrs(&caps[1]);
        let body = &caps[2];
        let Some(id) = model_code
            .captures(body)
            .map(|caps| caps[1].trim().to_string())
        else {
            continue;
        };
        let name = attrs.get("title").cloned().unwrap_or_else(|| id.clone());
        cards.push(CardData {
            raw_id: id.clone(),
            id,
            name,
            description: attrs.get("description").cloned(),
            context_window: parse_context_window(body),
            details: body.to_string(),
        });
    }

    // Previous-generation cards are self-closing and carry the model slug in
    // their documentation href. Context is enriched from OpenRouter below.
    let compact = Regex::new(r#"(?s)\{% card\s+([^%]*variant="model"[^%]*?)\s*/%\}"#).unwrap();
    for caps in compact.captures_iter(markdown) {
        let attrs = template_attrs(&caps[1]);
        let Some(raw_id) = attrs
            .get("href")
            .and_then(|href| href.rsplit('/').next())
            .filter(|id| !id.is_empty())
            .map(str::to_string)
        else {
            continue;
        };
        let name = attrs
            .get("title")
            .cloned()
            .unwrap_or_else(|| raw_id.clone());
        cards.push(CardData {
            id: raw_id.clone(),
            raw_id,
            name,
            description: attrs.get("description").cloned(),
            context_window: 0,
            details: String::new(),
        });
    }

    // Some endpoints (notably Pro/Preview rows) appear only in the model
    // tables. Parse every endpoint in those rows instead of treating the
    // cards as a complete catalog.
    let tables = Regex::new(r#"(?s)\{% table variant="model" %\}(.*?)\{% /table %\}"#).unwrap();
    let link = Regex::new(r#"\[([^\]]+)\]\(/docs/models/([^)]+)\)"#).unwrap();
    let endpoint = Regex::new(r"`([^`]+)`").unwrap();
    for table_caps in tables.captures_iter(markdown) {
        for chunk in table_caps[1].split("\n  ---") {
            let Some(link_caps) = link.captures(chunk) else {
                continue;
            };
            let name = link_caps[1].trim().to_string();
            let description = table_description(chunk);
            for id_caps in endpoint.captures_iter(chunk) {
                let raw_id = id_caps[1].trim().to_string();
                if raw_id.is_empty() || raw_id.chars().any(char::is_whitespace) {
                    continue;
                }
                cards.push(CardData {
                    id: raw_id.clone(),
                    raw_id,
                    name: name.clone(),
                    description: description.clone(),
                    context_window: 0,
                    details: chunk.to_string(),
                });
            }
        }
    }

    cards
}

fn table_description(chunk: &str) -> Option<String> {
    let mut lines = Vec::new();
    let mut after_link = false;
    for line in chunk.lines() {
        let trimmed = line.trim();
        if !after_link {
            if trimmed.contains("](/docs/models/") {
                after_link = true;
            }
            continue;
        }
        if trimmed.starts_with("`") || trimmed.starts_with("* `") {
            break;
        }
        let text = trimmed.strip_prefix("* ").unwrap_or(trimmed).trim();
        if !text.is_empty() && !text.starts_with("{%") {
            lines.push(text);
        }
    }
    let description = lines.join(" ");
    (!description.is_empty()).then_some(description)
}

/// The server provider calls `generateContent`. Model families that require
/// Live, media-generation, embedding, robotics, or other specialist APIs must
/// not be advertised in the chat catalog merely because they appear in the
/// same public model documentation.
fn is_generate_content_chat(card: &CardData) -> bool {
    let text = format!(
        "{} {} {} {}",
        card.id,
        card.name,
        card.description.as_deref().unwrap_or(""),
        card.details
    )
    .to_lowercase();
    let incompatible_text = [
        "live api",
        "real-time",
        "speech-to-speech",
        "text-to-speech",
        "speech synthesis",
        "transcribe",
        "image generation",
        "image editing",
        "video generation",
        "interactive worlds",
        "music generation",
        "computer use",
        "decisions api",
        "shut down",
    ];
    if incompatible_text.iter().any(|needle| text.contains(needle)) {
        return false;
    }
    let incompatible_id = [
        "live",
        "tts",
        "transcribe",
        "native-audio",
        "nano-banana",
        "-image",
        "omni",
        "genie",
        "lyria",
        "robotics",
        "computer-use",
        "embedding",
        "deep-research",
        "antigravity",
        "decision",
        "imagen",
    ];
    !incompatible_id
        .iter()
        .any(|needle| card.id.to_lowercase().contains(needle))
}

fn parse_context_window(text: &str) -> i64 {
    let re = Regex::new(r"(?i)(\d[\d,]*)\s*[kmM]\s*(?:token|context)").unwrap();
    if let Some(caps) = re.captures(text) {
        if let Some(g) = caps.get(1) {
            let n: i64 = g.as_str().replace(',', "").parse().unwrap_or(0);
            let whole = caps.get(0).map(|c| c.as_str()).unwrap_or("").to_lowercase();
            if whole.contains('m') {
                return n * 1_000_000;
            }
            if whole.contains('k') {
                return n * 1000;
            }
            return n;
        }
    }
    0
}

fn deduce_features(name: &str, desc: &str, id: &str) -> Vec<String> {
    let text = format!("{name} {desc} {id}").to_lowercase();

    if id.contains("embedding") || text.contains("embedding") {
        return vec!["embeddings".into()];
    }

    let mut features: Vec<String> = Vec::new();
    if text.contains("vision") || text.contains("image") || text.contains("multimodal") {
        features.push("vision".into());
    }
    if text.contains("audio")
        || text.contains("voice")
        || (text.contains("speech") && !text.contains("speech synthesis"))
    {
        features.push("audio".into());
    }
    if text.contains("video") {
        features.push("video".into());
    }
    if text.contains("code") || text.contains("coding") {
        features.push("code".into());
    }
    if text.contains("text-to-speech")
        || text.contains("speech synthesis")
        || text.contains("speech generation")
    {
        features.push("tts".into());
    }
    if text.contains("reasoning") {
        features.push("reasoning".into());
    }

    features.push("chat".into());
    features
}

fn normalize_for_match(id: &str) -> String {
    let mut s = strip_first(id, "google/");
    s = s.replace('.', "-");
    // Keep the replacement order stable because provider names can overlap.
    let suffix_pats = [
        r"-preview.*$",
        r"-deprecated$",
        r"-latest$",
        r"-0\d{3}$",
        r"-2$",
        r"-shut-down$",
        r"-tts$",
        r"-live$",
        r"-lite$",
        r"-pro$",
        r"-flash$",
        r"-max$",
        r"-research$",
        r"-image$",
        r"-robotics$",
        r"-embedding.*$",
    ];
    for pat in suffix_pats {
        if pat == r"-embedding.*$" {
            s = regex_replace(&s, pat, "-embedding");
        } else if let Some(m) = Regex::new(pat).unwrap().find(&s) {
            let mut tmp = s.clone();
            tmp.replace_range(m.start()..m.end(), "");
            s = tmp;
        }
    }
    // collapse double dashes
    let re = Regex::new(r"--+").unwrap();
    s = re.replace_all(&s, "-").into_owned();
    while s.ends_with('-') {
        s.pop();
    }
    s
}

fn parse_free_tiers(markdown: &str) -> HashMap<String, bool> {
    let heading = Regex::new(r#"(?m)^##\s+.+?\s+\{% id="([^"]+)"\s*%\}"#).unwrap();
    let model_link = Regex::new(r#"\[`([^`]+)`\]\(/docs/models/[^)]+\)"#).unwrap();
    let headings: Vec<_> = heading.captures_iter(markdown).collect();
    let mut result = HashMap::new();

    for (index, caps) in headings.iter().enumerate() {
        let start = caps.get(0).unwrap().end();
        let end = headings
            .get(index + 1)
            .and_then(|next| next.get(0))
            .map(|m| m.start())
            .unwrap_or(markdown.len());
        let section = &markdown[start..end];
        let lines: Vec<&str> = section.lines().collect();
        let Some(input_index) = lines
            .iter()
            .position(|line| line.trim_start().starts_with("* Input price"))
        else {
            continue;
        };
        let Some(free_cell) = lines
            .iter()
            .skip(input_index + 1)
            .map(|line| line.trim())
            .find(|line| line.starts_with("* "))
        else {
            continue;
        };
        let free_cell = free_cell.to_lowercase();
        let free_tier = if free_cell.contains("free of charge") {
            true
        } else if free_cell.contains("not available") {
            false
        } else {
            continue;
        };

        let mut ids: Vec<String> = model_link
            .captures_iter(section)
            .map(|caps| caps[1].trim().to_string())
            .collect();
        if ids.is_empty() {
            ids.push(caps[1].to_string());
        }
        for id in ids {
            result.insert(id, free_tier);
        }
    }

    result
}

async fn get_free_tiers() -> HashMap<String, bool> {
    let http_config = HttpConfig {
        timeout: Duration::from_secs(10),
        ..Default::default()
    };
    match get_text("https://aistudio.google.com/docs/pricing.md", &http_config).await {
        Ok(markdown) => parse_free_tiers(&markdown),
        Err(_) => HashMap::new(),
    }
}

async fn get_context_from_openrouter() -> HashMap<String, i64> {
    let http_config = HttpConfig {
        timeout: Duration::from_secs(10),
        ..Default::default()
    };
    let mut map = HashMap::new();
    if let Ok(value) = get_json("https://openrouter.ai/api/v1/models", &http_config).await {
        if let Some(arr) = value.get("data").and_then(|d| d.as_array()) {
            for m in arr {
                let id = m.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let ctx = m
                    .get("context_length")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                if id.starts_with("google/") && ctx > 0 {
                    let key = normalize_for_match(id);
                    let existing = map.get(&key).copied().unwrap_or(0);
                    // Prefer higher context window if multiple models map to
                    // the same key.
                    if existing == 0 || ctx > existing {
                        map.insert(key, ctx);
                    }
                }
            }
        }
    }
    map
}

async fn scrape_google_page() -> Result<Vec<Model>, String> {
    let resp = get_text(
        "https://aistudio.google.com/docs/models.md",
        &HttpConfig {
            headers: vec![
                ("User-Agent".into(), "Mozilla/5.0 GetModels".into()),
                ("Accept-Language".into(), "en-US,en;q=0.9".into()),
            ],
            timeout: Duration::from_secs(15),
            ..Default::default()
        },
    )
    .await
    .map_err(|e| e.to_string())?;

    let (ctx_map, free_tiers) = tokio::join!(get_context_from_openrouter(), get_free_tiers());
    let cards = extract_cards(&resp);
    let mut seen: HashSet<String> = HashSet::new();
    let mut models: Vec<Model> = Vec::new();

    for c in cards {
        if !is_generate_content_chat(&c) || seen.contains(&c.id) {
            continue;
        }
        seen.insert(c.id.clone());

        let scraped_ctx = if c.context_window > 0 {
            c.context_window
        } else {
            parse_context_window(c.description.as_deref().unwrap_or(""))
        };
        let or_ctx = ctx_map
            .get(&normalize_for_match(&c.id))
            .copied()
            .or_else(|| ctx_map.get(&normalize_for_match(&c.raw_id)).copied());
        let context_window = or_ctx.unwrap_or(scraped_ctx);

        models.push(Model {
            id: c.id.clone(),
            name: c.name,
            provider: "google".into(),
            gateway: None,
            context_window,
            supported_features: deduce_features(
                &c.id,
                c.description.as_deref().unwrap_or(""),
                &c.id,
            ),
            pricing: None,
            url: Some(format!(
                "https://aistudio.google.com/docs/models.md#{}",
                c.raw_id
            )),
            description: c
                .description
                .map(|s| s.chars().take(300).collect::<String>())
                .filter(|s| !s.is_empty()),
            free_tier: free_tiers.get(&c.id).copied(),
        });
    }

    Ok(models)
}

fn features_from_methods(m: &serde_json::Value, name: &str) -> Vec<String> {
    let methods: Vec<String> = m
        .get("supportedGenerationMethods")
        .and_then(|e| e.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_lowercase()))
                .collect()
        })
        .unwrap_or_default();

    let mut features: Vec<String> = Vec::new();
    if methods
        .iter()
        .any(|mt| mt.contains("generatecontent") || mt.contains("generatemessage"))
    {
        features.push("chat".into());
    }
    if methods
        .iter()
        .any(|mt| mt.contains("vision") || mt.contains("image"))
    {
        features.push("vision".into());
    }
    if methods
        .iter()
        .any(|mt| mt.contains("audio") || mt.contains("speech"))
    {
        features.push("audio".into());
    }
    if methods.iter().any(|mt| mt.contains("video")) {
        features.push("video".into());
    }
    if name.contains("embedding") {
        features.push("embeddings".into());
    }
    if features.is_empty() {
        features.push("chat".into());
    }
    features
}

/// If an API key is configured, try the API first, then fall through to the
/// documentation scraper.
pub async fn scrape_google(config: ProviderConfig) -> ScraperResult {
    if let Some(api_key) = config.api_key.as_deref() {
        let url = format!("{}/models", config.base_url);
        let http_config = HttpConfig {
            params: vec![("key".into(), api_key.to_string())],
            timeout: Duration::from_secs(10),
            ..Default::default()
        };
        if let Ok(value) = get_json(&url, &http_config).await {
            let free_tiers = get_free_tiers().await;
            let mut models = Vec::new();
            if let Some(arr) = value.get("models").and_then(|d| d.as_array()) {
                for m in arr {
                    let full_name = m.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let id = full_name.replacen("models/", "", 1);
                    let name = m
                        .get("displayName")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or(full_name)
                        .trim();
                    models.push(Model {
                        id: id.clone(),
                        name: name.to_string(),
                        provider: "google".into(),
                        gateway: None,
                        context_window: m
                            .get("inputTokenLimit")
                            .and_then(|v| v.as_i64())
                            .filter(|&n| n != 0)
                            .unwrap_or(0),
                        supported_features: features_from_methods(m, full_name),
                        pricing: None,
                        url: Some(format!("https://aistudio.google.com/docs/models.md#{id}")),
                        description: m
                            .get("description")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string()),
                        free_tier: free_tiers.get(&id).copied(),
                    });
                }
            }
            return ScraperResult::ok(models);
        }
        // fall through to scraper
    }

    match scrape_google_page().await {
        Ok(models) => ScraperResult::ok(models),
        Err(e) => ScraperResult::err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_catalog_preserves_preview_ids_tables_and_chat_scope() {
        let markdown = r##"
## Gemini 3  {% id="gemini-3" %}

{% card-grid %}
  {% card badge="Preview" description="Fast multimodal chat model." href="/docs/models/gemini-3-flash-preview" icon="spark" title="Gemini 3 Flash" variant="model" /%}
  {% card badge="Preview" description="Legacy Live API preview model." href="/docs/models/gemini-3.1-flash-live-preview" icon="settings_voice" title="Gemini 3.1 Flash Live" variant="model" /%}
{% /card-grid %}

## All Gemini 3 models  {% id="all-gemini-3-models" %}

{% table variant="model" %}
  * Model
  * Endpoint

  ---

  * [Gemini 3.1 Pro](/docs/models/gemini-3.1-pro-preview)
  * `gemini-3.1-pro-preview`

  ---

  * [Nano Banana Pro](/docs/models/gemini-3-pro-image)
  * `gemini-3-pro-image`

  ---

  * [Gemini 2.0 Flash](/docs/models/gemini-2.0-flash) (Shut down)
  * `gemini-2.0-flash`
{% /table %}
"##;
        let cards: Vec<_> = extract_cards(markdown)
            .into_iter()
            .filter(is_generate_content_chat)
            .collect();
        let ids: Vec<_> = cards.iter().map(|card| card.id.as_str()).collect();
        assert!(ids.contains(&"gemini-3-flash-preview"));
        assert!(ids.contains(&"gemini-3.1-pro-preview"));
        assert!(!ids.contains(&"gemini-3.1-flash-live-preview"));
        assert!(!ids.contains(&"gemini-3-pro-image"));
        assert!(!ids.contains(&"gemini-2.0-flash"));
    }

    #[test]
    fn pricing_markdown_derives_only_explicit_free_tier_evidence() {
        let pricing = r##"
## Gemini 4 Carbon  {% id="gemini-4-carbon" %}

*[`gemini-4-carbon`](/docs/models/gemini-4-carbon)*

{% table %}
  * Feature
  * Free Tier
  * Paid Tier

  ---

  * Input price
  * Not available
  * $4.00
{% /table %}

## Gemini 3 Flash Preview  {% id="gemini-3-flash-preview" %}

*[`gemini-3-flash-preview`](/docs/models/gemini-3-flash-preview)*

{% table %}
  * Feature
  * Free Tier
  * Paid Tier

  ---

  * Input price (text, image, video)
  * Free of charge
  * $0.50
{% /table %}
"##;
        let tiers = parse_free_tiers(pricing);
        assert_eq!(tiers.get("gemini-4-carbon"), Some(&false));
        assert_eq!(tiers.get("gemini-3-flash-preview"), Some(&true));
        assert!(!tiers.contains_key("gemini-unknown"));
    }

    #[test]
    fn absent_context_is_unknown_instead_of_defaulted() {
        assert_eq!(parse_context_window("no token evidence"), 0);
        assert_eq!(parse_context_window("*Context* **1M tokens**"), 1_000_000);
    }
}
