//! OpenAI-compatible proxy endpoints with resilient fallback retries.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use axum::body::Bytes;
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use futures::future::join_all;
use serde_json::{json, Value};

use crate::db::connection::db;
use crate::providers::base::ProviderError;
use crate::routes::middleware::{
    estimate_input_tokens, malformed_json, normalize_messages, validate_chat_body_value,
};
use crate::routes::stream_handler::{handle_standard_completion, handle_streaming_completion};
use crate::services::ratelimit::{
    get_sticky_model, record_request, record_tokens, set_cooldown, set_sticky_model,
};
use crate::services::router::{
    record_rate_limit_hit, record_success, route_request_with_policy, RouteResult,
};
use crate::services::telemetry::{record_observation, ObservationOutcome, RuntimeObservation};
use crate::types::{ChatCompletionResponse, ChatMessage, CompletionOptions};

// Virtual "auto" model. Clients like Hermes require a non-empty `model` field
// on every request, but freellmapi's whole point is to pick the model itself.
// Requesting this id means "let the router decide" — identical to omitting
// `model` entirely.
const AUTO_MODEL_ID: &str = "auto";

fn is_auto_model(model_id: Option<&String>) -> bool {
    model_id.map(|s| s.as_str()) == Some(AUTO_MODEL_ID)
}

const MAX_RETRIES: i64 = 30;

/// `errorMessage.slice(0, 60)` — UTF-8-safe prefix.
fn preview(s: &str, max: usize) -> &str {
    let mut end = max.min(s.len());
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Routing errors carry their HTTP status; anything out of range defaults to
/// 503.
fn extract_status(status: u16) -> u16 {
    if (100..600).contains(&status) {
        status
    } else {
        503
    }
}

fn is_retryable_error(err: &ProviderError) -> bool {
    let msg = err.message.to_lowercase();
    [
        // Out of credits on this key/model: another candidate may still answer.
        "402",
        "payment required",
        "add credits",
        "429",
        "rate limit",
        "too many requests",
        "quota",
        "resource_exhausted",
        "aborted",
        "timeout",
        "etimedout",
        "econnrefused",
        "econnreset",
        "503",
        "unavailable",
        "500",
        "internal server error",
        "invalid url",
        "invalid uri",
        "401",
        "403",
        "unauthorized",
        "forbidden",
        "sign in",
    ]
    .iter()
    .any(|p| msg.contains(p))
}

/// `GET /v1/models` — OpenAI-compatible /models endpoint (used by Hermes for
/// metadata).
/// `GET /v1/models`. Chat models are listed with their declared capabilities.
/// `?capability=<name>` lists the declared models for a non-chat operation,
/// for example `?capability=speech`.
pub async fn list_models(Query(params): Query<HashMap<String, String>>) -> Response {
    if let Some(name) = params.get("capability") {
        return list_media_models(name).await;
    }
    let (rows, declared) = {
        let conn = db().lock().await;
        let declared = declared_media_capabilities(&conn);
        let rows: Vec<(String, String, String, Option<i64>)> = conn
            .prepare(
                "SELECT platform, model_id, display_name, context_window FROM models \
             WHERE enabled = 1 ORDER BY intelligence_rank",
            )
            .and_then(|mut s| {
                s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .unwrap_or_default();
        (rows, declared)
    };

    let mut data = vec![json!({
        "id": AUTO_MODEL_ID,
        "object": "model",
        "created": 0,
        "owned_by": "freellmapi",
        "name": "Auto (router picks the best available model)",
        "context_window": Value::Null,
        "capabilities": ["chat"],
    })];
    for (platform, model_id, display_name, context_window) in rows {
        let mut capabilities = vec!["chat".to_string()];
        if let Some(extra) = declared.get(&(platform.clone(), model_id.clone())) {
            capabilities.extend(extra.iter().cloned());
        }
        data.push(json!({
            "id": model_id,
            "object": "model",
            "created": 0,
            "owned_by": platform,
            "name": display_name,
            "context_window": context_window,
            "capabilities": capabilities,
        }));
    }

    axum::Json(json!({ "object": "list", "data": data, "provider_selection": true }))
        .into_response()
}

/// Declared non-chat capabilities per (platform, model_id).
fn declared_media_capabilities(
    conn: &rusqlite::Connection,
) -> HashMap<(String, String), Vec<String>> {
    let mut map: HashMap<(String, String), Vec<String>> = HashMap::new();
    let Ok(mut stmt) = conn.prepare(
        "SELECT platform, model_id, capability FROM media_models WHERE enabled = 1 \
         ORDER BY capability",
    ) else {
        return map;
    };
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    });
    if let Ok(rows) = rows {
        for (platform, model_id, capability) in rows.flatten() {
            map.entry((platform, model_id))
                .or_default()
                .push(capability);
        }
    }
    map
}

async fn list_media_models(name: &str) -> Response {
    let Some(capability) = crate::providers::Capability::parse(name) else {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({"error": {"message": format!("Unknown capability '{name}'"), "type": "invalid_request_error"}})),
        )
            .into_response();
    };
    let rows: Vec<(String, String)> = {
        let conn = db().lock().await;
        conn.prepare(
            "SELECT platform, model_id FROM media_models WHERE capability = ?1 AND enabled = 1 \
             ORDER BY priority, id",
        )
        .and_then(|mut s| {
            s.query_map(rusqlite::params![capability.as_str()], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap_or_default()
    };
    let data: Vec<Value> = rows
        .into_iter()
        .map(|(platform, model_id)| {
            json!({
                "id": model_id,
                "object": "model",
                "created": 0,
                "owned_by": platform,
                "capabilities": [capability.as_str()],
            })
        })
        .collect();
    axum::Json(json!({ "object": "list", "data": data })).into_response()
}

#[allow(clippy::too_many_arguments)]
fn log_request(
    platform: String,
    model_id: String,
    status: &'static str,
    input_tokens: i64,
    output_tokens: i64,
    latency_ms: i64,
    error: Option<String>,
    status_code: Option<u16>,
    record_telemetry: bool,
) {
    tokio::spawn(async move {
        {
            let conn = db().lock().await;
            conn.execute(
                "INSERT INTO requests (platform, model_id, status, input_tokens, output_tokens, latency_ms, error) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![platform, model_id, status, input_tokens, output_tokens, latency_ms, error],
            )
            .ok();
        }
        if record_telemetry {
            let _ = record_observation(
                &platform,
                &model_id,
                RuntimeObservation {
                    outcome: ObservationOutcome::Failure {
                        status_code,
                        message: error.unwrap_or_default(),
                    },
                    latency_ms: Some(latency_ms),
                    ttft_ms: None,
                    output_tokens: Some(output_tokens),
                    generation_duration_ms: None,
                },
            )
            .await;
        }
    });
}

/// `POST /v1/chat/completions`
pub async fn chat_completions(body: Bytes) -> Response {
    // validateChatBody
    let raw: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => return malformed_json(),
    };
    let data = match validate_chat_body_value(&raw) {
        Ok(d) => d,
        Err(e) => return e.json(),
    };

    let start = chrono::Utc::now().timestamp_millis();
    let requested_model = data.model.clone();
    // FreeLLMAPI extension: pin the exact catalog deployment, without
    // forwarding the selector to the upstream OpenAI-compatible API.
    let requested_provider = match raw.get("provider") {
        None => None,
        Some(Value::String(platform))
            if !platform.is_empty()
                && platform.len() <= 128
                && platform.bytes().all(|b| {
                    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':')
                }) =>
        {
            Some(platform.as_str())
        }
        Some(_) => {
            return error_json(
                StatusCode::BAD_REQUEST,
                "invalid_request_error",
                "provider must be an exact platform ID from GET /v1/models (owned_by).",
            );
        }
    };
    if requested_provider.is_some()
        && (is_auto_model(requested_model.as_ref())
            || requested_model
                .as_deref()
                .is_none_or(|model| model.trim().is_empty()))
    {
        return error_json(
            StatusCode::BAD_REQUEST,
            "invalid_request_error",
            "An explicit model is required when provider is set.",
        );
    }
    let stream = data.stream.unwrap_or(false);
    let n = data.n.unwrap_or(1);
    let messages_raw = raw.get("messages").cloned().unwrap_or(json!([]));
    let messages = match normalize_messages(&messages_raw) {
        Ok(m) => m,
        Err(e) => return e.json(),
    };

    let options = CompletionOptions::from_request(&data);
    let estimated_input_tokens = estimate_input_tokens(&messages);
    let estimated_total = estimated_input_tokens + options.max_tokens.unwrap_or(1000);

    // Resolve preferred model: use requested model if specified, sticky
    // session for auto. An explicit model choice may be forwarded when the
    // catalog lacks context evidence; automatic fallback remains conservative.
    let is_specific_model = !is_auto_model(requested_model.as_ref()) && requested_model.is_some();
    let mut routing_policy = crate::services::model_metadata::routing::RoutingPolicy::from_request(
        &raw,
        estimated_input_tokens,
        options.max_tokens.unwrap_or(1000),
    );
    routing_policy.allow_unknown_context = is_specific_model;
    if let Some(platform) = requested_provider {
        routing_policy.allowed_providers.push(platform.to_owned());
    }
    let mut preferred_model: Option<i64> = None;
    if is_auto_model(requested_model.as_ref()) {
        preferred_model = get_sticky_model(&messages);
    } else if let Some(ref requested) = requested_model {
        // Find the specific model in DB by modelId
        let conn = db().lock().await;
        preferred_model = conn
            .query_row(
                "SELECT id FROM models WHERE model_id = ?1 AND enabled = 1 \
                 AND (?2 IS NULL OR platform = ?2)",
                rusqlite::params![requested, requested_provider],
                |r| r.get(0),
            )
            .ok();
        // Release the lock before the checks below, which take it again.
        drop(conn);
        tracing::info!(
            "[Proxy] Requested specific model: {requested}, found ID: {preferred_model:?}, isSpecific: {is_specific_model}"
        );
        // A requested model is never silently replaced by another one.
        match preferred_model {
            None => {
                let target = match requested_provider {
                    Some(platform) => format!("Model '{requested}' on provider '{platform}'"),
                    None => format!("Model '{requested}'"),
                };
                return error_json(
                    StatusCode::NOT_FOUND,
                    "invalid_request_error",
                    &format!("{target} is not available. See GET /v1/models."),
                );
            }
            Some(id) => {
                let decision = {
                    let conn = db().lock().await;
                    let effective = if requested_provider.is_some() {
                        crate::services::model_metadata::routing::configured_policy(
                            &conn,
                            &routing_policy,
                        )
                    } else {
                        routing_policy.clone()
                    };
                    crate::services::model_metadata::routing::evaluate(&conn, id, &effective)
                };
                if let Ok(decision) = decision {
                    let missing: Vec<String> = decision
                        .rejection_reasons
                        .iter()
                        .filter_map(|r| {
                            r.strip_prefix("capability:")
                                .and_then(|rest| rest.strip_suffix(":unsupportedOrUnknown"))
                                .map(str::to_string)
                        })
                        .collect();
                    if !missing.is_empty() {
                        return error_json(
                            StatusCode::BAD_REQUEST,
                            "invalid_request_error",
                            &format!(
                                "Model '{requested}' has no verified support for: {}. Choose a model that accepts this input.",
                                missing.join(", ")
                            ),
                        );
                    }
                    if requested_provider.is_some() {
                        let has = |name: &str| decision.rejection_reasons.iter().any(|r| r == name);
                        if has("providerUnavailable") || has("fallbackDisabled") {
                            return error_json(
                                StatusCode::SERVICE_UNAVAILABLE,
                                "provider_configuration_error",
                                "The selected deployment is not enabled in the provider or fallback configuration.",
                            );
                        }
                        if has("providerNotAllowed") {
                            return error_json(
                                StatusCode::FORBIDDEN,
                                "routing_error",
                                "The selected provider is not allowed by the configured routing policy.",
                            );
                        }
                        if has("quotaOrRateLimit") {
                            return error_json(
                                StatusCode::TOO_MANY_REQUESTS,
                                "provider_rate_limit_error",
                                "The selected deployment reached its configured quota or cooldown.",
                            );
                        }
                    }
                }
            }
        }
    }

    if let Some(platform) = requested_provider {
        routing_policy.exact_model_db_id = preferred_model;
        let conn = db().lock().await;
        let (configured, ready) = conn
            .query_row(
                "SELECT COUNT(*), COUNT(CASE WHEN status != 'rate_limited' THEN 1 END) \
             FROM api_keys WHERE platform = ?1 AND enabled = 1 AND status != 'invalid'",
                [platform],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
            .unwrap_or_default();
        if configured == 0 {
            return error_json(
                StatusCode::SERVICE_UNAVAILABLE,
                "provider_configuration_error",
                "No enabled, usable provider key is configured for this deployment.",
            );
        }
        if ready == 0 {
            return error_json(
                StatusCode::TOO_MANY_REQUESTS,
                "provider_rate_limit_error",
                "All keys for this provider are currently rate limited.",
            );
        }
    }

    let mut skip_keys: HashSet<String> = HashSet::new();
    let mut last_error: Option<String> = None;

    // Resilient Retry Loop
    for attempt in 0..MAX_RETRIES {
        let route = {
            let conn = db().lock().await;
            route_request_with_policy(
                &conn,
                estimated_total,
                if !skip_keys.is_empty() {
                    Some(&skip_keys)
                } else {
                    None
                },
                preferred_model,
                &routing_policy,
            )
        };
        let route = match route {
            Ok(r) => r,
            Err(err) => {
                if requested_provider.is_some() {
                    return error_json(
                        StatusCode::from_u16(extract_status(err.status))
                            .unwrap_or(StatusCode::SERVICE_UNAVAILABLE),
                        "routing_error",
                        &err.message,
                    );
                }
                if is_specific_model {
                    return error_json(
                        StatusCode::SERVICE_UNAVAILABLE,
                        "routing_error",
                        &format!(
                            "Requested model '{}' is not available right now: {}",
                            requested_model.as_deref().unwrap_or_default(),
                            err.message
                        ),
                    );
                }
                if let Some(ref last) = last_error {
                    return (
                        StatusCode::TOO_MANY_REQUESTS,
                        axum::Json(json!({
                            "error": {
                                "message": format!("All models rate-limited. Last error: {last}"),
                                "type": "rate_limit_error",
                            }
                        })),
                    )
                        .into_response();
                }
                let status = extract_status(err.status);
                return (
                    StatusCode::from_u16(status).unwrap_or(StatusCode::SERVICE_UNAVAILABLE),
                    axum::Json(json!({
                        "error": { "message": err.message, "type": "routing_error" }
                    })),
                )
                    .into_response();
            }
        };

        // A specific model must be the one routed to; never substitute another.
        if is_specific_model
            && (requested_model.as_deref() != Some(route.model_id.as_str())
                || requested_provider.is_some_and(|platform| platform != route.platform))
        {
            return error_json(
                StatusCode::SERVICE_UNAVAILABLE,
                "routing_error",
                &format!(
                    "Requested model '{}' is not available right now (no usable key or it is cooling down).",
                    requested_model.as_deref().unwrap_or_default()
                ),
            );
        }

        // Provider call — runs WITHOUT the DB lock held.
        let call: Result<Response, ProviderError> = if stream {
            handle_streaming_completion(
                &route,
                messages.clone(),
                options.clone(),
                estimated_input_tokens,
                start,
                attempt,
            )
            .await
            .inspect(|_| {
                // Record usage after the response starts.
                record_request(&route.platform, &route.model_id, route.key_id);
            })
        } else if n > 1 {
            handle_parallel(route.clone(), messages.clone(), options.clone(), n, attempt).await
        } else {
            handle_standard_completion(&route, messages.clone(), options.clone(), attempt, start)
                .await
                .inspect(|_| {
                    record_request(&route.platform, &route.model_id, route.key_id);
                })
        };

        let Err(err) = call else {
            return call.unwrap_ok();
        };

        let error_message = err.message.clone();
        tracing::error!(
            "[Proxy] Error: {{ platform: {}, model: {}, error: {error_message}, attempt: {attempt} }}",
            route.platform,
            route.model_id
        );
        log_request(
            route.platform.clone(),
            route.model_id.clone(),
            "error",
            estimated_input_tokens,
            0,
            chrono::Utc::now().timestamp_millis() - start,
            Some(error_message.clone()),
            err.status,
            !(!stream && n > 1),
        );

        if requested_provider.is_some() {
            return deployment_error_response(&route, &err);
        }

        if is_retryable_error(&err) {
            // If a specific model was requested, don't fallback - return
            // error immediately.
            if is_specific_model {
                return provider_error_response(&route, &error_message);
            }

            skip_keys.insert(format!(
                "{}:{}:{}",
                route.platform, route.model_id, route.key_id
            ));
            set_cooldown(&route.platform, &route.model_id, route.key_id, 600_000);
            record_rate_limit_hit(route.model_db_id);
            last_error = Some(error_message.clone());
            tracing::info!(
                "[Proxy] {} from {}, falling back ({}/{})",
                preview(&error_message, 60),
                route.display_name,
                attempt + 1,
                MAX_RETRIES
            );
            continue;
        }

        // Check if this is a 404 error indicating model no longer available
        let is_model_not_found = error_message.contains("404")
            && (error_message.contains("no longer available")
                || error_message.contains("paid model")
                || error_message.contains("not found")
                || error_message.contains("model.*not found"));

        if is_model_not_found {
            // Mark the key as invalid for this specific model since it's no
            // longer available.
            {
                let conn = db().lock().await;
                conn.execute(
                    "UPDATE api_keys SET status = 'invalid', last_checked_at = datetime('now') \
                     WHERE platform = ?1 AND id = ?2",
                    rusqlite::params![route.platform, route.key_id],
                )
                .ok();
            }
            tracing::info!(
                "[Proxy] Marked key {} ({}:{}) as invalid due to 404: {error_message}",
                route.key_id,
                route.platform,
                route.model_id
            );
        }

        // Non-retryable provider error (and the 404 case above — no retry).
        return provider_error_response(&route, &error_message);
    }

    // Exhausted Retries
    (
        StatusCode::TOO_MANY_REQUESTS,
        axum::Json(json!({
            "error": {
                "message": format!("All models rate-limited after {MAX_RETRIES} attempts. Last: {}", last_error.unwrap_or_default()),
                "type": "rate_limit_error",
            }
        })),
    )
        .into_response()
}

/// OpenAI-shaped error body with the given status.
fn error_json(status: StatusCode, kind: &str, message: &str) -> Response {
    (
        status,
        axum::Json(json!({ "error": { "message": message, "type": kind } })),
    )
        .into_response()
}

fn provider_error_response(route: &RouteResult, error_message: &str) -> Response {
    (
        StatusCode::BAD_GATEWAY,
        axum::Json(json!({
            "error": {
                "message": format!("Provider error ({}): {error_message}", route.display_name),
                "type": "provider_error",
            }
        })),
    )
        .into_response()
}

/// A pinned request must report what happened to the selected deployment.
fn deployment_error_response(route: &RouteResult, error: &ProviderError) -> Response {
    let (status, kind, message) = match error.status {
        Some(429) => (
            StatusCode::TOO_MANY_REQUESTS,
            "provider_rate_limit_error",
            "Provider quota or rate limit reached.",
        ),
        Some(401 | 403) => (
            StatusCode::BAD_GATEWAY,
            "provider_authentication_error",
            "The provider rejected its credentials or access to this model.",
        ),
        Some(402) => (
            StatusCode::BAD_GATEWAY,
            "provider_payment_required",
            "The provider requires credits for this request.",
        ),
        Some(404 | 405 | 501) => (
            StatusCode::BAD_GATEWAY,
            "provider_endpoint_error",
            "The provider did not recognize this model or API endpoint.",
        ),
        Some(400 | 415 | 422) => (
            StatusCode::BAD_GATEWAY,
            "provider_request_error",
            "The provider rejected the request format or capabilities.",
        ),
        _ => (
            StatusCode::BAD_GATEWAY,
            "provider_error",
            "The provider did not return a usable response.",
        ),
    };
    let mut response = (
        status,
        axum::Json(json!({
            "error": { "message": message, "type": kind, "upstream_status": error.status }
        })),
    )
        .into_response();
    if let Ok(value) = format!("{}/{}", route.platform, route.model_id).parse() {
        response.headers_mut().insert("x-routed-via", value);
    }
    response
}

/// The `n > 1` parallel branch: fire `n` requests at the same provider and
/// return merged choices. Each provider attempt gets its own telemetry sample
/// so aggregate wall-clock time cannot inflate output throughput.
async fn handle_parallel(
    route: RouteResult,
    messages: Vec<ChatMessage>,
    options: CompletionOptions,
    n: i64,
    attempt: i64,
) -> Result<Response, ProviderError> {
    let calls = (0..n).map(|_| async {
        let started = Instant::now();
        let result = route
            .provider
            .chat_completion(&route.api_key, &messages, &route.model_id, &options)
            .await;
        (
            result,
            started.elapsed().as_millis().min(i64::MAX as u128) as i64,
        )
    });
    let timed_results = join_all(calls).await;
    let mut results: Vec<ChatCompletionResponse> = Vec::with_capacity(timed_results.len());
    let mut first_error: Option<ProviderError> = None;
    for (result, latency_ms) in timed_results {
        match result {
            Ok(response) => {
                record_request(&route.platform, &route.model_id, route.key_id);
                record_tokens(
                    &route.platform,
                    &route.model_id,
                    route.key_id,
                    response.usage.total_tokens,
                );
                record_success(route.model_db_id);
                let _ = record_observation(
                    &route.platform,
                    &route.model_id,
                    RuntimeObservation {
                        outcome: ObservationOutcome::Success,
                        latency_ms: Some(latency_ms),
                        ttft_ms: None,
                        output_tokens: Some(response.usage.completion_tokens),
                        generation_duration_ms: None,
                    },
                )
                .await;
                results.push(response);
            }
            Err(error) => {
                let _ = record_observation(
                    &route.platform,
                    &route.model_id,
                    RuntimeObservation {
                        outcome: ObservationOutcome::Failure {
                            status_code: error.status,
                            message: error.message.clone(),
                        },
                        latency_ms: Some(latency_ms),
                        ttft_ms: None,
                        output_tokens: None,
                        generation_duration_ms: None,
                    },
                )
                .await;
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
    }
    if let Some(error) = first_error {
        return Err(error);
    }

    let mut merged_choices: Vec<Value> = Vec::new();
    let mut total_usage = json!({
        "prompt_tokens": 0,
        "completion_tokens": 0,
        "total_tokens": 0,
    });
    for r in &results {
        let offset = merged_choices.len() as i64;
        for ch in &r.choices {
            let mut v = serde_json::to_value(ch).unwrap();
            if let Some(obj) = v.as_object_mut() {
                obj.insert("index".to_string(), json!(ch.index + offset));
            }
            merged_choices.push(v);
        }
        let tu = total_usage.as_object_mut().unwrap();
        for (k, val) in [
            ("prompt_tokens", r.usage.prompt_tokens),
            ("completion_tokens", r.usage.completion_tokens),
            ("total_tokens", r.usage.total_tokens),
        ] {
            tu.insert(k.to_string(), json!(tu[k].as_i64().unwrap_or(0) + val));
        }
    }

    set_sticky_model(&messages, route.model_db_id);

    let mut response = (
        StatusCode::OK,
        axum::Json(json!({
            "id": results.first().map(|r| r.id.clone()).unwrap_or_default(),
            "object": "chat.completion",
            "created": chrono::Utc::now().timestamp(),
            "model": route.model_id,
            "choices": merged_choices,
            "usage": total_usage,
        })),
    )
        .into_response();
    {
        let h = response.headers_mut();
        h.insert(
            "x-routed-via",
            format!("{}/{}", route.platform, route.model_id)
                .parse()
                .unwrap(),
        );
        if attempt > 0 {
            h.insert("x-fallback-attempts", attempt.to_string().parse().unwrap());
        }
    }
    Ok(response)
}

/// Small extension to unwrap `Result<Response, _>` in the match-free flow.
trait UnwrapOk<T, E: std::fmt::Debug> {
    fn unwrap_ok(self) -> T;
}
impl<T, E: std::fmt::Debug> UnwrapOk<T, E> for Result<T, E> {
    fn unwrap_ok(self) -> T {
        match self {
            Ok(v) => v,
            Err(e) => panic!("unexpected error: {e:?}"),
        }
    }
}
