use std::{env, net::SocketAddr, sync::Arc};

use elarumi_auth::ApiKeyStore;
use elarumi_gateway::app;
use elarumi_providers::{
    ProviderRegistry,
    anthropic::AnthropicProvider,
    openai_compatible::OpenAiCompatibleProvider,
};
use tokio::net::TcpListener;
use tracing::info;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let host = env::var("ELARUMI_HOST").unwrap_or_else(|_| "0.0.0.0".to_owned());
    let port = env::var("ELARUMI_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(3000);
    let address: SocketAddr = format!("{host}:{port}").parse()?;

    let database_url = env::var("ELARUMI_DATABASE_URL")
        .unwrap_or_else(|_| "sqlite://elarumi.db?mode=rwc".to_owned());
    let keys = ApiKeyStore::connect(&database_url).await?;
    let admin_token = env::var("ELARUMI_ADMIN_TOKEN")
        .ok()
        .filter(|token| !token.trim().is_empty());

    let mut registry = ProviderRegistry::new();
    if let Some(key) = env::var("OPENAI_API_KEY")
        .ok()
        .filter(|value| !value.trim().is_empty())
    {
        registry.register(OpenAiCompatibleProvider::new(
            "openai",
            "https://api.openai.com/v1",
            key,
            vec![
                "gpt-4.1".into(),
                "gpt-4.1-mini".into(),
                "gpt-4o-mini".into(),
            ],
        ));
    }
    if let Some(key) = env::var("DEEPSEEK_API_KEY")
        .ok()
        .filter(|value| !value.trim().is_empty())
    {
        registry.register(OpenAiCompatibleProvider::new(
            "deepseek",
            "https://api.deepseek.com",
            key,
            vec!["deepseek-chat".into(), "deepseek-reasoner".into()],
        ));
    }
    if let Some(key) = env::var("ANTHROPIC_API_KEY")
        .ok()
        .filter(|value| !value.trim().is_empty())
    {
        registry.register(AnthropicProvider::new(
            key,
            vec![
                "claude-sonnet-4-5-20250929".into(),
                "claude-haiku-4-5-20251001".into(),
            ],
        ));
    }

    let providers = Arc::new(registry);
    let listener = TcpListener::bind(address).await?;
    info!(%address, provider_count = providers.provider_count(), "Elarumi AI server listening");
    if admin_token.is_none() {
        tracing::warn!("ELARUMI_ADMIN_TOKEN is unset; API-key administration is disabled");
    }
    if providers.provider_count() == 0 {
        tracing::warn!("No provider API keys configured; inference is unavailable");
    }

    axum::serve(listener, app(providers, keys, admin_token)).await?;
    Ok(())
}
