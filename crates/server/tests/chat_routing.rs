//! Chat routing rules: no silent substitution of a requested model, and
//! automatic fallback past an out-of-credits (402) candidate.

mod common;

use axum::body::Bytes;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::post;
use axum::Router;
use serde_json::{json, Value};

/// Chat upstream: models whose name contains "paid" answer 402; others answer.
async fn mock_chat(body: Bytes) -> axum::response::Response {
    let req: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let model = req["model"].as_str().unwrap_or_default().to_string();
    assert!(req.get("provider").is_none(), "the selector is proxy-local");
    if model == "probe-empty-stream" {
        return (
            [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
            "",
        )
            .into_response();
    }
    if let Some(kind) = model.strip_prefix("stream-finish-") {
        let chunk = |delta: Value, finish_reason: Option<&str>| {
            json!({
                "id": "chatcmpl-test", "object": "chat.completion.chunk", "created": 0,
                "model": model, "choices": [{"index": 0, "delta": delta, "finish_reason": finish_reason}]
            })
        };
        let content = json!({"content": "Partial answer"});
        let body = match kind {
            "first" => format!("data: {}\n\n", chunk(content, Some("length"))),
            "later" => {
                let mut usage = chunk(json!({}), None);
                usage["choices"] = json!([]);
                usage["usage"] =
                    json!({"prompt_tokens": 2, "completion_tokens": 13, "total_tokens": 15});
                format!(
                    "data: {}\n\ndata: {}\n\ndata: {usage}\n\n",
                    chunk(content, None),
                    chunk(json!({}), Some("content_filter"))
                )
            }
            _ => format!("data: {}\n\n", chunk(content, None)),
        };
        return (
            [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
            body + "data: [DONE]\n\n",
        )
            .into_response();
    }
    if model == "probe-rate-limit" || model == "probe-missing-api" || model == "probe-auth" {
        let status = match model.as_str() {
            "probe-rate-limit" => StatusCode::TOO_MANY_REQUESTS,
            "probe-missing-api" => StatusCode::NOT_FOUND,
            _ => StatusCode::UNAUTHORIZED,
        };
        return (
            status,
            axum::Json(json!({"error": {"message": "mock provider was reached"}})),
        )
            .into_response();
    }
    if model.contains("paid") {
        return (
            StatusCode::PAYMENT_REQUIRED,
            axum::Json(
                json!({"error": {"message": "Add credits to continue, or switch to a free model"}}),
            ),
        )
            .into_response();
    }
    axum::Json(json!({
        "id": "chatcmpl-test",
        "object": "chat.completion",
        "created": 0,
        "model": model,
        "choices": [{
            "index": 0,
            "message": {"role": "assistant", "content": format!("answer from {model}")},
            "finish_reason": "stop"
        }],
        "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}
    }))
    .into_response()
}

async fn start_mock() -> String {
    let app = Router::new().route("/v1/chat/completions", post(mock_chat));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}/v1")
}

/// Creates a custom chat provider with one key and returns its platform id.
async fn add_provider(base_url: &str) -> String {
    let (encrypted, iv, tag) = server::crypto::encrypt("chat-key");
    let conn = server::db::connection::db().lock().await;
    let name = format!("chat-mock-{}", rand::random::<u64>());
    conn.execute(
        "INSERT INTO custom_providers (name, base_url, enabled, capabilities) VALUES (?1, ?2, 1, '[\"chat\"]')",
        rusqlite::params![name, base_url],
    )
    .unwrap();
    let platform = format!("custom:{}", conn.last_insert_rowid());
    conn.execute(
        "INSERT INTO api_keys (platform, label, encrypted_key, iv, auth_tag, status, enabled) \
         VALUES (?1, 'test', ?2, ?3, ?4, 'unknown', 1)",
        rusqlite::params![platform, encrypted, iv, tag],
    )
    .unwrap();
    platform
}

/// Adds an enabled chat model to the fallback chain at `priority`.
async fn add_model(platform: &str, model_id: &str, priority: i64) {
    let conn = server::db::connection::db().lock().await;
    conn.execute(
        "INSERT INTO models (platform, model_id, display_name, intelligence_rank, speed_rank, context_window, enabled) \
         VALUES (?1, ?2, ?2, 50, 50, 100000, 1)",
        rusqlite::params![platform, model_id],
    )
    .unwrap();
    let id = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO fallback_config (model_db_id, priority, manual_priority, enabled) VALUES (?1, ?2, ?2, 1)",
        rusqlite::params![id, priority],
    )
    .unwrap();
}

async fn chat(app: &axum::Router, key: &str, model: &str) -> common::TestResponse {
    common::post_json(
        app,
        "/v1/chat/completions",
        key,
        json!({"model": model, "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await
}

#[tokio::test]
async fn unknown_requested_model_is_not_silently_replaced() {
    let app = common::setup().await;
    let res = chat(&app.app, &app.api_key, "routing-no-such-model").await;
    common::expect_status(&res, StatusCode::NOT_FOUND);
    assert!(res.text.contains("is not available"), "{}", res.text);
}

#[tokio::test]
async fn requested_model_that_runs_out_of_credits_is_not_substituted() {
    let app = common::setup().await;
    let base = start_mock().await;
    let platform = add_provider(&base).await;
    add_model(&platform, "gate-paid-model", 0).await;
    add_model(&platform, "gate-free-model", 1).await;

    let res = chat(&app.app, &app.api_key, "gate-paid-model").await;
    // The free model would answer, but the caller asked for this one.
    assert_ne!(res.status, StatusCode::OK.as_u16(), "{}", res.text);
    assert!(
        res.text.contains("402") || res.text.contains("Add credits"),
        "{}",
        res.text
    );
}

#[tokio::test]
async fn auto_routing_falls_back_past_out_of_credits_candidate() {
    let app = common::setup().await;
    let base = start_mock().await;
    let platform = add_provider(&base).await;
    add_model(&platform, "auto-paid-model", 0).await;
    add_model(&platform, "auto-free-model", 1).await;

    let res = chat(&app.app, &app.api_key, "auto").await;
    common::expect_status(&res, StatusCode::OK);
    let content = res.body["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or_default();
    assert!(content.contains("answer from"), "{content}");
}

async fn pinned(
    app: &common::TestApp,
    provider: &str,
    model: &str,
    stream: bool,
) -> common::TestResponse {
    common::post_json(
        &app.app,
        "/v1/chat/completions",
        &app.api_key,
        json!({"provider": provider, "model": model, "stream": stream,
               "messages": [{"role": "user", "content": "hi"}]}),
    )
    .await
}

#[tokio::test]
async fn provider_resolves_duplicate_model_ids_to_exact_deployment() {
    let app = common::setup().await;
    let base = start_mock().await;
    let a = add_provider(&base).await;
    let b = add_provider(&base).await;
    let model = "shared/model";
    add_model(&a, model, 0).await;
    add_model(&b, model, 1).await;

    for provider in [&a, &b] {
        let res = pinned(&app, provider, model, false).await;
        common::expect_status(&res, StatusCode::OK);
        assert_eq!(
            res.headers["x-routed-via"].to_str().unwrap(),
            format!("{provider}/{model}")
        );
        assert!(!res.headers.contains_key("x-fallback-attempts"));
    }
    let res = pinned(&app, "not-configured", model, false).await;
    common::expect_status(&res, StatusCode::NOT_FOUND);
    let res = pinned(&app, &b, "auto", false).await;
    common::expect_status(&res, StatusCode::BAD_REQUEST);

    server::db::db()
        .lock()
        .await
        .execute("UPDATE api_keys SET enabled = 0 WHERE platform = ?1", [&b])
        .unwrap();
    let res = pinned(&app, &b, model, false).await;
    common::expect_status(&res, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(res.body["error"]["type"], "provider_configuration_error");
    assert!(!res.headers.contains_key("x-routed-via"));
}

#[tokio::test]
async fn pinned_requests_distinguish_quota_auth_endpoint_and_empty_stream() {
    let app = common::setup().await;
    let provider = add_provider(&start_mock().await).await;
    for (model, upstream, status, kind) in [
        (
            "probe-rate-limit",
            Some(429),
            StatusCode::TOO_MANY_REQUESTS,
            "provider_rate_limit_error",
        ),
        (
            "probe-missing-api",
            Some(404),
            StatusCode::BAD_GATEWAY,
            "provider_endpoint_error",
        ),
        (
            "probe-auth",
            Some(401),
            StatusCode::BAD_GATEWAY,
            "provider_authentication_error",
        ),
        (
            "probe-empty-stream",
            None,
            StatusCode::BAD_GATEWAY,
            "provider_error",
        ),
    ] {
        add_model(&provider, model, 0).await;
        let res = pinned(&app, &provider, model, true).await;
        common::expect_status(&res, status);
        assert_eq!(res.body["error"]["type"], kind);
        assert_eq!(res.body["error"]["upstream_status"], json!(upstream));
        assert_eq!(
            res.headers["x-routed-via"].to_str().unwrap(),
            format!("{provider}/{model}")
        );
        assert!(!res.headers.contains_key("x-fallback-attempts"));
    }
}

#[tokio::test]
async fn chat_stream_reports_one_finish_reason_and_separate_usage() {
    let app = common::setup().await;
    let provider = add_provider(&start_mock().await).await;
    for (kind, include_usage, expected_finish) in [
        ("first", false, "length"),
        ("later", true, "content_filter"),
        ("missing", true, "stop"),
    ] {
        let model = format!("stream-finish-{kind}");
        add_model(&provider, &model, 0).await;
        let res = common::post_json(
            &app.app,
            "/v1/chat/completions",
            &app.api_key,
            json!({"provider": provider, "model": model, "stream": true,
                   "stream_options": {"include_usage": include_usage},
                   "messages": [{"role": "user", "content": "hi"}]}),
        )
        .await;
        common::expect_status(&res, StatusCode::OK);
        let mut events: Vec<_> = res
            .text
            .lines()
            .filter_map(|line| line.strip_prefix("data: "))
            .collect();
        assert_eq!(events.pop(), Some("[DONE]"));
        let chunks: Vec<Value> = events
            .into_iter()
            .map(|event| serde_json::from_str(event).unwrap())
            .collect();
        assert_eq!(
            chunks[0]["choices"][0]["delta"]["content"],
            "Partial answer"
        );
        let reasons: Vec<_> = chunks
            .iter()
            .filter_map(|chunk| chunk["choices"][0]["finish_reason"].as_str())
            .collect();
        assert_eq!(reasons, [expected_finish], "{kind}");
        if include_usage {
            let (last, earlier) = chunks.split_last().unwrap();
            assert_eq!(last["choices"], json!([]));
            let expected_tokens = if kind == "later" { 13 } else { 4 };
            assert_eq!(last["usage"]["completion_tokens"], expected_tokens);
            assert!(earlier
                .iter()
                .all(|chunk| chunk.get("usage") == Some(&Value::Null)));
        } else {
            assert_eq!(chunks.len(), 1);
            assert!(chunks[0]["usage"].is_null());
        }
    }
}
