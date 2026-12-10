//! Anthropic Messages API adapter.

use async_trait::async_trait;
use elarumi_core::{
    ChatChoice, ChatCompletionRequest, ChatCompletionResponse, ChatMessage, MessageRole,
    ModelInfo, TokenUsage,
};
use serde_json::{Value, json};

use crate::{ChatProvider, ProviderError};

pub struct AnthropicProvider {
    api_key: String,
    client: reqwest::Client,
    known_models: Vec<String>,
}

impl AnthropicProvider {
    pub fn new(api_key: impl Into<String>, known_models: Vec<String>) -> Self {
        Self {
            api_key: api_key.into(),
            client: reqwest::Client::new(),
            known_models,
        }
    }
}

#[async_trait]
impl ChatProvider for AnthropicProvider {
    fn id(&self) -> &'static str {
        "anthropic"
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
                owned_by: "anthropic".into(),
            })
            .collect())
    }

    async fn complete(
        &self,
        request: ChatCompletionRequest,
    ) -> Result<ChatCompletionResponse, ProviderError> {
        let system = request
            .messages
            .iter()
            .filter(|message| {
                matches!(
                    message.role,
                    MessageRole::System | MessageRole::Developer
                )
            })
            .map(|message| message.content.as_str())
            .collect::<Vec<_>>()
            .join("\n\n");
        let messages = request
            .messages
            .iter()
            .filter(|message| {
                !matches!(
                    message.role,
                    MessageRole::System | MessageRole::Developer
                )
            })
            .map(|message| {
                json!({
                    "role": if message.role == MessageRole::Assistant { "assistant" } else { "user" },
                    "content": message.content
                })
            })
            .collect::<Vec<_>>();
        let mut body = json!({
            "model": request.model,
            "messages": messages,
            "max_tokens": request.max_tokens.unwrap_or(1024),
            "stream": false
        });
        if !system.is_empty() {
            body["system"] = json!(system);
        }
        if let Some(temperature) = request.temperature {
            body["temperature"] = json!(temperature);
        }

        let response = self
            .client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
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
                "Anthropic returned HTTP {status}"
            )));
        }

        let content = payload["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|block| block["text"].as_str())
            .collect::<String>();
        let input = payload["usage"]["input_tokens"].as_u64().unwrap_or(0);
        let output = payload["usage"]["output_tokens"].as_u64().unwrap_or(0);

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
                finish_reason: payload["stop_reason"].as_str().map(str::to_owned),
            }],
            usage: Some(TokenUsage {
                prompt_tokens: input,
                completion_tokens: output,
                total_tokens: input + output,
            }),
        })
    }
}
