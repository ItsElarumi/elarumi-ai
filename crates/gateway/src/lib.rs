//! HTTP gateway for the normalized Elarumi AI API.

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    routing::{get, post},
};
use elarumi_core::{ChatCompletionRequest, ChatCompletionResponse};
use elarumi_providers::ProviderRegistry;
use serde_json::{Value, json};

#[derive(Clone)]
struct AppState {
    providers: Arc<ProviderRegistry>,
}

/// Build the HTTP router. Authentication must be added before public inference use.
pub fn app(providers: Arc<ProviderRegistry>) -> Router {
    let state = AppState { providers };

    Router::new()
        .route("/healthz", get(health))
        .route("/readyz", get(readiness))
        .route("/v1/models", get(models))
        .route("/v1/chat/completions", post(chat_completions))
        .with_state(state)
}

async fn health() -> Json<Value> {
    Json(json!({
        "status": "ok",
        "service": "elarumi-ai"
    }))
}

async fn readiness(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    let count = state.providers.provider_count();
    let status = if count > 0 {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };

    (
        status,
        Json(json!({
            "status": if count > 0 { "ready" } else { "no_providers_configured" },
            "provider_count": count
        })),
    )
}

async fn models(State(state): State<AppState>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let data = state
        .providers
        .list_models()
        .await
        .map_err(internal_error)?;
    Ok(Json(json!({
        "object": "list",
        "data": data
    })))
}

async fn chat_completions(
    State(state): State<AppState>,
    Json(request): Json<ChatCompletionRequest>,
) -> Result<Json<ChatCompletionResponse>, (StatusCode, Json<Value>)> {
    let provider = state
        .providers
        .provider_for_model(&request.model)
        .ok_or_else(|| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({
                    "error": {
                        "type": "model_unavailable",
                        "message": format!("No configured provider supports model '{}'.", request.model)
                    }
                })),
            )
        })?;

    let response = provider.complete(request).await.map_err(internal_error)?;
    Ok(Json(response))
}

fn internal_error(error: impl std::fmt::Display) -> (StatusCode, Json<Value>) {
    tracing::error!(error = %error, "gateway request failed");
    (
        StatusCode::BAD_GATEWAY,
        Json(json!({
            "error": {
                "type": "upstream_error",
                "message": "The provider request could not be completed."
            }
        })),
    )
}
