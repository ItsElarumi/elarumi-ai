use std::{env, net::SocketAddr, sync::Arc};

use elarumi_gateway::app;
use elarumi_providers::ProviderRegistry;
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

    // Provider adapters are registered here as they are implemented.
    let providers = Arc::new(ProviderRegistry::new());
    let listener = TcpListener::bind(address).await?;

    info!(%address, "Elarumi AI server listening");
    info!("No provider adapters registered; inference requests will be unavailable.");

    axum_serve(listener, app(providers)).await?;
    Ok(())
}

async fn axum_serve(listener: TcpListener, router: axum::Router) -> Result<(), std::io::Error> {
    axum::serve(listener, router).await
}
