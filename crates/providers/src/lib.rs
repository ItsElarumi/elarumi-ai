//! Provider abstraction, adapters, and in-process registry.

pub mod anthropic;
pub mod openai_compatible;

use std::sync::Arc;

use async_trait::async_trait;
use elarumi_core::{ChatCompletionRequest, ChatCompletionResponse, ModelInfo};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProviderError {
    #[error("no provider is configured for model '{0}'")]
    ModelUnavailable(String),
    #[error("provider request failed: {0}")]
    Upstream(String),
}

/// Implement this trait to add an AI provider adapter.
#[async_trait]
pub trait ChatProvider: Send + Sync {
    fn id(&self) -> &'static str;

    fn supports_model(&self, model: &str) -> bool;

    async fn models(&self) -> Result<Vec<ModelInfo>, ProviderError>;

    async fn complete(
        &self,
        request: ChatCompletionRequest,
    ) -> Result<ChatCompletionResponse, ProviderError>;
}

/// Registry of provider adapters available to this server process.
#[derive(Default)]
pub struct ProviderRegistry {
    providers: Vec<Arc<dyn ChatProvider>>,
}

impl ProviderRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register<P>(&mut self, provider: P)
    where
        P: ChatProvider + 'static,
    {
        self.providers.push(Arc::new(provider));
    }

    pub fn provider_for_model(&self, model: &str) -> Option<Arc<dyn ChatProvider>> {
        self.providers
            .iter()
            .find(|provider| provider.supports_model(model))
            .cloned()
    }

    pub async fn list_models(&self) -> Result<Vec<ModelInfo>, ProviderError> {
        let mut models = Vec::new();
        for provider in &self.providers {
            models.extend(provider.models().await?);
        }
        Ok(models)
    }

    pub fn provider_count(&self) -> usize {
        self.providers.len()
    }
}
