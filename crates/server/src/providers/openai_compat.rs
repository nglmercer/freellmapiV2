//! Generic OpenAI-compatible provider implementation.

use async_trait::async_trait;
use serde_json::json;
use tokio::sync::mpsc;

use super::base::{normalize_choices, send_request, ChunkReceiver, Provider, ProviderError};
use super::capabilities::{
    Capability, CapabilitySet, EmbeddingProvider, ImageProvider, SpeechProvider,
    TranscriptionProvider, VideoProvider,
};
use crate::types::{ChatCompletionChunk, ChatCompletionResponse, ChatMessage, CompletionOptions};

/// Generic provider for platforms that use an OpenAI-compatible API.
/// Covers: Groq, Cerebras, SambaNova, NVIDIA NIM, Mistral, OpenRouter,
/// GitHub Models, Zhipu, Ollama Cloud, Kilo, Pollinations, LLM7, and any
/// custom provider.
pub struct OpenAICompatProvider {
    pub platform: String,
    pub provider_name: String,
    pub base_url: String,
    pub extra_headers: Vec<(String, String)>,
    pub validate_url: Option<String>,
    /// Per-provider HTTP timeout override. Cloud APIs finish in ~15s;
    /// locally-hosted inference (llama.cpp / vLLM on CPU) can take 30-120s
    /// for long prompts. Default 15000.
    pub timeout_ms: u64,
    /// Operations this endpoint supports beyond chat. Opt-in per provider and
    /// per model family; chat is always included.
    pub capabilities: CapabilitySet,
}

pub(crate) const ANONYMOUS_KEY: &str = "anonymous";

pub struct OpenAICompatOptions {
    pub platform: String,
    pub name: String,
    pub base_url: String,
    pub extra_headers: Vec<(String, String)>,
    pub validate_url: Option<String>,
    pub timeout_ms: u64,
}

impl OpenAICompatProvider {
    /// Declares the non-chat operations this endpoint supports.
    pub fn with_capabilities(mut self, caps: CapabilitySet) -> Self {
        self.capabilities = caps.with(Capability::Chat);
        self
    }

    pub fn new(opts: OpenAICompatOptions) -> Self {
        Self {
            capabilities: CapabilitySet::chat_only(),
            platform: opts.platform,
            provider_name: opts.name,
            base_url: opts.base_url,
            extra_headers: opts.extra_headers,
            validate_url: opts.validate_url,
            timeout_ms: opts.timeout_ms,
        }
    }

    /// Adds provider authentication unless the stored credential is the
    /// dashboard's explicit anonymous-access sentinel. Some anonymous
    /// providers (notably LLM7) treat any bearer token as an account key, so
    /// sending the sentinel upstream would incorrectly consume a nonexistent
    /// account's quota instead of using the IP-based anonymous quota.
    pub(crate) fn authorize(
        &self,
        req: reqwest::RequestBuilder,
        api_key: &str,
    ) -> reqwest::RequestBuilder {
        let mut req = req;
        if api_key != ANONYMOUS_KEY {
            req = req.header("Authorization", format!("Bearer {api_key}"));
        }
        for (k, v) in &self.extra_headers {
            req = req.header(k.as_str(), v.as_str());
        }
        req
    }

    fn body(
        &self,
        model_id: &str,
        messages: &[ChatMessage],
        options: &CompletionOptions,
        stream: bool,
    ) -> serde_json::Value {
        // Send only the supported fields, with model and messages first;
        // absent options are omitted.
        let mut obj = serde_json::Map::new();
        obj.insert("model".to_string(), json!(model_id));
        obj.insert(
            "messages".to_string(),
            serde_json::to_value(messages).unwrap(),
        );
        macro_rules! opt_put {
            ($k:expr, $v:expr) => {
                if let Some(v) = $v {
                    obj.insert($k.to_string(), serde_json::to_value(v).unwrap());
                }
            };
        }
        opt_put!("temperature", options.temperature);
        opt_put!("max_tokens", options.max_tokens);
        opt_put!("top_p", options.top_p);
        opt_put!("seed", options.seed);
        opt_put!("frequency_penalty", options.frequency_penalty);
        opt_put!("presence_penalty", options.presence_penalty);
        opt_put!("user", options.user.as_ref());
        opt_put!("response_format", options.response_format.as_ref());
        opt_put!("tools", options.tools.as_ref());
        opt_put!("tool_choice", options.tool_choice.as_ref());
        opt_put!("parallel_tool_calls", options.parallel_tool_calls);
        opt_put!("logprobs", options.logprobs);
        opt_put!("top_logprobs", options.top_logprobs);
        opt_put!("stop", options.stop.as_ref());
        if stream {
            obj.insert("stream".to_string(), json!(true));
        }
        serde_json::Value::Object(obj)
    }

    async fn post(
        &self,
        api_key: &str,
        body: serde_json::Value,
    ) -> Result<reqwest::Response, ProviderError> {
        let req = self
            .authorize(
                super::base::http_client().post(format!("{}/chat/completions", self.base_url)),
                api_key,
            )
            .header("Content-Type", "application/json");
        let res = send_request(req.json(&body), Some(self.timeout_ms)).await?;
        Ok(res)
    }

    pub(super) async fn error_from_response(res: reqwest::Response, name: &str) -> ProviderError {
        let status = res.status().as_u16();
        let text = res.text().await.unwrap_or_default();
        let message = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| {
                v.get("error")
                    .and_then(|e| e.get("message"))
                    .and_then(|m| m.as_str())
                    .map(|s| s.to_string())
            })
            .unwrap_or_else(|| format!("HTTP {status}"));
        ProviderError::http(status, format!("{name} API error {status}: {message}"))
    }
}

#[async_trait]
impl Provider for OpenAICompatProvider {
    fn platform(&self) -> String {
        self.platform.clone()
    }

    fn capabilities(&self) -> CapabilitySet {
        self.capabilities.clone()
    }

    fn speech(&self) -> Option<&dyn SpeechProvider> {
        self.capabilities
            .contains(Capability::Speech)
            .then_some(self as &dyn SpeechProvider)
    }

    fn images(&self) -> Option<&dyn ImageProvider> {
        (self.capabilities.contains(Capability::ImageGeneration)
            || self.capabilities.contains(Capability::ImageEdit))
        .then_some(self as &dyn ImageProvider)
    }

    fn video(&self) -> Option<&dyn VideoProvider> {
        self.capabilities
            .contains(Capability::VideoGeneration)
            .then_some(self as &dyn VideoProvider)
    }

    fn embeddings(&self) -> Option<&dyn EmbeddingProvider> {
        self.capabilities
            .contains(Capability::Embeddings)
            .then_some(self as &dyn EmbeddingProvider)
    }

    fn transcription(&self) -> Option<&dyn TranscriptionProvider> {
        (self.capabilities.contains(Capability::Transcription)
            || self.capabilities.contains(Capability::Translation))
        .then_some(self as &dyn TranscriptionProvider)
    }

    fn name(&self) -> String {
        self.provider_name.clone()
    }

    async fn chat_completion(
        &self,
        api_key: &str,
        messages: &[ChatMessage],
        model_id: &str,
        options: &CompletionOptions,
    ) -> Result<ChatCompletionResponse, ProviderError> {
        let body = self.body(model_id, messages, options, false);
        let res = self.post(api_key, body).await?;
        if !res.status().is_success() {
            return Err(Self::error_from_response(res, &self.provider_name).await);
        }
        let mut data: ChatCompletionResponse = res
            .json()
            .await
            .map_err(|e| ProviderError::new(format!("Failed to parse response: {e}")))?;
        normalize_choices(&mut data);
        data._routed_via = Some(crate::types::RoutedVia {
            platform: self.platform.clone(),
            model: model_id.to_string(),
        });
        Ok(data)
    }

    async fn stream_chat_completion(
        &self,
        api_key: &str,
        messages: &[ChatMessage],
        model_id: &str,
        options: &CompletionOptions,
    ) -> Result<ChunkReceiver, ProviderError> {
        let body = self.body(model_id, messages, options, true);
        let res = self.post(api_key, body).await?;
        if !res.status().is_success() {
            return Err(Self::error_from_response(res, &self.provider_name).await);
        }

        let (tx, rx) = mpsc::channel::<Result<ChatCompletionChunk, ProviderError>>(64);
        let err_name = self.provider_name.clone();
        tokio::spawn(async move {
            use futures::StreamExt;
            let mut stream = res.bytes_stream();
            // Buffer bytes (not chars) so multi-byte UTF-8 sequences split
            // across TCP chunks aren't corrupted during streaming decode.
            let mut buffer: Vec<u8> = Vec::new();
            while let Some(chunk) = stream.next().await {
                let chunk = match chunk {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = tx
                            .send(Err(ProviderError::new(format!(
                                "{err_name} stream error: {e}"
                            ))))
                            .await;
                        return;
                    }
                };
                buffer.extend_from_slice(&chunk);
                // Split on '\n', keep trailing incomplete piece in buffer
                while let Some(pos) = buffer.iter().position(|&b| b == b'\n') {
                    let line: Vec<u8> = buffer.drain(..=pos).collect();
                    let line = line.trim_ascii();
                    if line.is_empty() || !line.starts_with(b"data: ") {
                        continue;
                    }
                    let data = &line[6..];
                    if data == b"[DONE]" {
                        return; // channel closes, generator returns
                    }
                    let text = String::from_utf8_lossy(data);
                    if let Ok(parsed) = serde_json::from_str::<ChatCompletionChunk>(&text) {
                        if tx.send(Ok(parsed)).await.is_err() {
                            return; // consumer dropped
                        }
                    }
                    // Skip malformed chunks rather than aborting the stream.
                }
            }
        });
        Ok(rx)
    }

    async fn validate_key(&self, api_key: &str) -> Result<bool, ProviderError> {
        // Note: transport errors (DNS / timeout / TLS) propagate to the caller.
        // health.rs catches them and marks status='error' WITHOUT incrementing
        // the consecutive-failure counter — only confirmed 401/403 disables a
        // key.
        let url = self
            .validate_url
            .clone()
            .unwrap_or_else(|| format!("{}/models", self.base_url));
        let req = self.authorize(super::base::http_client().get(&url), api_key);
        let res = send_request(req, Some(10000)).await?;
        Ok(res.status().as_u16() != 401 && res.status().as_u16() != 403)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider() -> OpenAICompatProvider {
        OpenAICompatProvider::new(OpenAICompatOptions {
            platform: "test".into(),
            name: "Test".into(),
            base_url: "https://example.test/v1".into(),
            extra_headers: vec![("X-Provider".into(), "yes".into())],
            validate_url: None,
            timeout_ms: 1000,
        })
    }

    #[test]
    fn anonymous_sentinel_omits_upstream_authorization() {
        let req = provider()
            .authorize(
                super::super::base::http_client().get("https://example.test/v1/models"),
                ANONYMOUS_KEY,
            )
            .build()
            .unwrap();
        assert!(req.headers().get("Authorization").is_none());
        assert_eq!(req.headers().get("X-Provider").unwrap(), "yes");
    }

    #[test]
    fn real_keys_still_send_upstream_authorization() {
        let req = provider()
            .authorize(
                super::super::base::http_client().get("https://example.test/v1/models"),
                "real-key",
            )
            .build()
            .unwrap();
        assert_eq!(
            req.headers().get("Authorization").unwrap(),
            "Bearer real-key"
        );
    }
}
