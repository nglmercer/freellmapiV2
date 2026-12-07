//! User- and agent-contributed metadata evidence.
//!
//! Contributed rows are evidence, never verified facts: values are typed and
//! validated against the same metric registry as machine-readable sources,
//! confidence is capped low, and provenance is retained with the original
//! submission.

use super::metrics;
use super::types::{MetadataObservation, MetricScope, MetricValue};
use chrono::Utc;
use rusqlite::{params, Connection};
use serde_json::{json, Map, Value};

pub const MODEL_REQUEST_SOURCE: &str = "model-requests";
pub const CONTRIBUTED_TTL_SECONDS: i64 = 86_400;
pub const MAX_CONFIDENCE: f64 = 0.4;

pub fn valid_agent_id(agent: &str) -> bool {
    (2..=64).contains(&agent.len())
        && agent.chars().enumerate().all(|(i, c)| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || (i > 0 && matches!(c, '-' | '_'))
        })
}

pub fn ensure_source(conn: &Connection, source: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO metadata_sources(id,enabled,ttl_seconds) VALUES(?1,1,?2)",
        params![source, CONTRIBUTED_TTL_SECONDS],
    )?;
    Ok(())
}

fn typed_value(raw: &Value) -> Option<MetricValue> {
    if raw.get("type").is_some() && raw.get("value").is_some() {
        return serde_json::from_value(raw.clone()).ok();
    }
    None
}

fn raw_value(metric: &str, raw: &Value) -> Result<MetricValue, String> {
    let definition =
        metrics::definition(metric).ok_or_else(|| format!("Unknown metric: {metric}"))?;
    if let Some(value) = typed_value(raw) {
        let valid = matches!(
            (&value, definition.value_type),
            (MetricValue::Number(_), "number")
                | (MetricValue::Boolean(_), "boolean")
                | (MetricValue::Text(_), "text")
                | (MetricValue::Json(_), "json")
        );
        if valid {
            return Ok(value);
        }
        return Err(format!("Invalid typed value for {metric}"));
    }
    match definition.value_type {
        "number" => raw
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0)
            .map(MetricValue::Number)
            .ok_or_else(|| format!("{metric} requires a non-negative finite number")),
        "boolean" => raw
            .as_bool()
            .map(MetricValue::Boolean)
            .ok_or_else(|| format!("{metric} requires a boolean")),
        "text" => raw
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 8192)
            .map(|s| MetricValue::Text(s.to_string()))
            .ok_or_else(|| format!("{metric} requires text up to 8192 bytes")),
        "json" => raw
            .as_array()
            .filter(|_| raw.to_string().len() <= 4096)
            .map(|_| MetricValue::Json(raw.clone()))
            .ok_or_else(|| format!("{metric} requires a JSON array")),
        _ => Err(format!("Unsupported metric type for {metric}")),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build_observation(
    source: &str,
    source_model_id: &str,
    model_id: &str,
    provider: Option<&str>,
    canonical_hint: Option<&str>,
    metric: &str,
    raw: &Value,
    scope: MetricScope,
    reason: &str,
    actor: &str,
    confidence: f64,
    observed_at: Option<String>,
    benchmark_version: Option<String>,
) -> Result<MetadataObservation, String> {
    let definition =
        metrics::definition(metric).ok_or_else(|| format!("Unknown metric: {metric}"))?;
    let observation = MetadataObservation {
        source: source.into(),
        source_model_id: source_model_id.into(),
        model_id: model_id.into(),
        provider: provider.map(str::to_owned),
        canonical_hint: canonical_hint.map(str::to_owned),
        metric: metric.into(),
        value: raw_value(metric, raw)?,
        unit: definition.unit.into(),
        scope,
        fetched_at: Utc::now(),
        observed_at,
        benchmark_version,
        confidence: confidence.clamp(0.0, MAX_CONFIDENCE),
        verified: false,
        original_value: Some(json!({
            "submittedValue": raw,
            "provenance": {"actor": actor, "reason": reason}
        })),
    };
    if metrics::validate(&observation) {
        Ok(observation)
    } else {
        Err(format!("Invalid value for {metric}"))
    }
}

fn canonical_field_key(key: &str) -> &str {
    match key {
        "contextWindow" | "context" => "context.total",
        "inputContext" => "context.input",
        "outputContext" => "context.output",
        "freeTier" | "free" => "availability.free",
        "openWeights" => "identity.open_weights",
        "name" => "identity.name",
        "family" => "identity.family",
        "publisher" => "identity.publisher",
        "description" => "identity.description",
        "license" => "identity.license",
        "releaseDate" => "identity.release_date",
        "parameters" => "identity.parameters",
        "tools" => "capability.tools",
        "vision" => "capability.vision",
        "reasoning" => "capability.reasoning",
        "structuredOutput" => "capability.structured_output",
        "audioInput" => "capability.audio_input",
        "videoInput" => "capability.video_input",
        "inputModalities" => "modalities.input",
        "outputModalities" => "modalities.output",
        "supportedParameters" => "parameters.supported",
        other => other,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn observations_from_fields(
    source: &str,
    source_model_id: &str,
    model_id: &str,
    provider: Option<&str>,
    fields: &Map<String, Value>,
    reason: &str,
    actor: &str,
) -> Result<Vec<MetadataObservation>, String> {
    if fields.len() > 50 {
        return Err("At most 50 proposed fields are accepted".into());
    }
    let scope = if provider.is_some() {
        MetricScope::ProviderDeployment
    } else {
        MetricScope::CanonicalModel
    };
    let mut expanded = Vec::new();
    for (key, value) in fields {
        if key == "pricing" {
            let object = value
                .as_object()
                .ok_or_else(|| "pricing must be an object".to_string())?;
            for (aliases, metric) in [
                (["prompt", "input"], "price.input"),
                (["completion", "output"], "price.output"),
                (["cachedInput", "cached_input"], "price.cached_input"),
            ] {
                if let Some((_, raw)) = aliases
                    .iter()
                    .find_map(|alias| object.get(*alias).map(|v| (alias, v)))
                {
                    expanded.push((metric, raw.clone()));
                }
            }
        } else {
            expanded.push((canonical_field_key(key), value.clone()));
        }
    }
    let rows = expanded
        .into_iter()
        .map(|(metric, raw)| {
            build_observation(
                source,
                source_model_id,
                model_id,
                provider,
                None,
                metric,
                &raw,
                scope,
                reason,
                actor,
                MAX_CONFIDENCE,
                None,
                None,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    if rows.is_empty() {
        return Err("fields did not contain supported metadata".into());
    }
    Ok(rows)
}

pub fn insert_pending_observation(
    conn: &Connection,
    observation: &MetadataObservation,
) -> rusqlite::Result<()> {
    let value = serde_json::to_string(&observation.value).expect("validated metric value");
    let original = observation.original_value.as_ref().map(Value::to_string);
    conn.prepare_cached(
        "INSERT INTO model_metadata_observations(source,source_model_id,model_id,provider,canonical_hint,canonical_model_id,deployment_id,target_key,metric,scope,value_json,unit,fetched_at,observed_at,benchmark_version,confidence,verified,original_json,match_status)
        VALUES(?1,?2,?3,?4,?5,NULL,NULL,'',?6,?7,?8,?9,?10,?11,?12,?13,0,?14,'unmatched')
        ON CONFLICT(source,source_model_id,scope,metric,benchmark_version) DO UPDATE SET
          model_id=excluded.model_id,provider=excluded.provider,canonical_hint=excluded.canonical_hint,
          canonical_model_id=NULL,deployment_id=NULL,target_key='',value_json=excluded.value_json,
          unit=excluded.unit,fetched_at=excluded.fetched_at,observed_at=excluded.observed_at,
          confidence=excluded.confidence,original_json=excluded.original_json,match_status='unmatched'
        WHERE model_metadata_observations.verified=0",
    )?
    .execute(params![
        observation.source,
        observation.source_model_id,
        observation.model_id,
        observation.provider,
        observation.canonical_hint,
        observation.metric,
        observation.scope.key(),
        value,
        observation.unit,
        observation.fetched_at.to_rfc3339(),
        observation.observed_at,
        observation.benchmark_version.as_deref().unwrap_or(""),
        observation.confidence,
        original,
    ])?;
    Ok(())
}

pub fn upsert_review_decision(
    conn: &Connection,
    source: &str,
    source_model_id: &str,
    decision: &str,
    reason: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO metadata_match_decisions(source,source_model_id,decision,canonical_model_id,reason,updated_at)
         VALUES(?1,?2,?3,NULL,?4,?5)
         ON CONFLICT(source,source_model_id) DO UPDATE SET
           decision=CASE WHEN metadata_match_decisions.decision IN ('matched','rejected') THEN metadata_match_decisions.decision ELSE excluded.decision END,
           canonical_model_id=CASE WHEN metadata_match_decisions.decision IN ('matched','rejected') THEN metadata_match_decisions.canonical_model_id ELSE NULL END,
           reason=CASE WHEN metadata_match_decisions.decision IN ('matched','rejected') THEN metadata_match_decisions.reason ELSE excluded.reason END,
           updated_at=CASE WHEN metadata_match_decisions.decision IN ('matched','rejected') THEN metadata_match_decisions.updated_at ELSE excluded.updated_at END",
        params![source, source_model_id, decision, reason, Utc::now().to_rfc3339()],
    )?;
    Ok(())
}

pub fn record_submission_audit(
    conn: &Connection,
    source: &str,
    source_model_id: &str,
    reason: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO metadata_match_audit(source,source_model_id,decision,previous_canonical_id,canonical_model_id,reason,created_at)
         VALUES(?1,?2,'submitted',NULL,NULL,?3,?4)",
        params![source, source_model_id, reason, Utc::now().to_rfc3339()],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_agent_identity() {
        assert!(valid_agent_id("research-bot_1"));
        assert!(!valid_agent_id("Research"));
        assert!(!valid_agent_id("-bad"));
        assert!(!valid_agent_id("x"));
    }

    #[test]
    fn expands_proposed_fields() {
        let fields = serde_json::json!({"contextWindow":128000,"freeTier":true,"pricing":{"prompt":0,"completion":0}})
            .as_object()
            .unwrap()
            .clone();
        let rows = observations_from_fields(
            MODEL_REQUEST_SOURCE,
            "google/model",
            "model",
            Some("google"),
            &fields,
            "test",
            "tester",
        )
        .unwrap();
        assert!(rows.iter().any(|o| o.metric == "context.total"));
        assert!(rows.iter().any(|o| o.metric == "availability.free"));
        assert!(rows.iter().any(|o| o.metric == "price.input"));
        assert!(rows
            .iter()
            .all(|o| !o.verified && o.confidence <= MAX_CONFIDENCE));
    }
}
