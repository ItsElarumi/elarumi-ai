//! Adapter for OpenAI-compatible Chat Completions APIs.

use async_trait::async_trait;
use elarumi_core::{
    ChatChoice, ChatCompletionRequest, ChatCompletionResponse, ChatMessage, MessageRole,
    ModelInfo, TokenUsage,
};
use serde_json::{Value, json};

use crate::{ChatProvider, ProviderError};

pub struct OpenAiCompatibleProvider {
    id: &'static str,
    base_url: String,
    api_key: String,
    client: reqwest::Client,
    known_models: Vec<String>,
}

impl OpenAiCompatibleProvider {
    pub fn new(
        id: &'static str,
        base_url: impl Into<String>,
        api_key: impl Into<String>,
        known_models: Vec<String>,
    ) -> Self {
        Self {
            id,
            base_url: base_url.into().trim_end_matches('/').to_owned(),
            api_key: api_key.into(),
            client: reqwest::Client::new(),
            known_models,
        }
    }
}

#[async_trait]
impl ChatProvider for OpenAiCompatibleProvider {
    fn id(&self) -> &'static str {
        self.id
    }

    fn supports_model(&self, model: &str) -> bool {
        self.known_models.iter().any(|known| known == model)
    }

    async fn models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        Ok(self
            .known_models
            .iter()
            .map(|id| ModelInfo {
                id: id.clone(),
                object: "model".into(),
                owned_by: self.id.into(),
            })
            .collect())
    }

    async fn complete(
        &self,
        request: ChatCompletionRequest,
    ) -> Result<ChatCompletionResponse, ProviderError> {
        let body = json!({
            "model": request.model,
            "messages": request.messages,
            "temperature": request.temperature,
            "max_tokens": request.max_tokens,
            "stream": false
        });
        let response = self
            .client
            .post(format!("{}/chat/completions", self.base_url))
            .bearer_auth(&self.api_key)
            .json(&body)
            .send()
            .await
            .map_err(|error| ProviderError::Upstream(error.to_string()))?;
        let status = response.status();
        let payload: Value = response
            .json()
            .await
            .map_err(|error| ProviderError::Upstream(error.to_string()))?;
        if !status.is_success() {
            return Err(ProviderError::Upstream(format!(
                "{} returned HTTP {}",
                self.id, status
            )));
        }

        let choice = payload["choices"]
            .get(0)
            .ok_or_else(|| ProviderError::Upstream("provider returned no choices".into()))?;
        let content = choice["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let usage = payload.get("usage").map(|usage| {
            let input = usage["prompt_tokens"].as_u64().unwrap_or(0);
            let output = usage["completion_tokens"].as_u64().unwrap_or(0);
            TokenUsage {
                prompt_tokens: input,
                completion_tokens: output,
                total_tokens: usage["total_tokens"]
                    .as_u64()
                    .unwrap_or(input + output),
            }
        });

        Ok(ChatCompletionResponse {
            id: payload["id"].as_str().unwrap_or("unknown").to_owned(),
            object: "chat.completion".into(),
            model: payload["model"]
                .as_str()
                .unwrap_or(&request.model)
                .to_owned(),
            choices: vec![ChatChoice {
                index: 0,
                message: ChatMessage {
                    role: MessageRole::Assistant,
                    content,
                },
                finish_reason: choice["finish_reason"].as_str().map(str::to_owned),
            }],
            usage,
        })
    }
}
