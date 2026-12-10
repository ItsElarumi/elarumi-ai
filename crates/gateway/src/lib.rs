//! Authenticated HTTP gateway with API-key administration and per-key rate limits.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode, header},
    routing::{delete, get, post},
};
use elarumi_auth::{ApiKeyStore, AuthError};
use elarumi_core::{ChatCompletionRequest, ChatCompletionResponse};
use elarumi_providers::ProviderRegistry;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

#[derive(Clone)]
struct AppState {
    providers: Arc<ProviderRegistry>,
    keys: ApiKeyStore,
    admin_token: Option<Arc<String>>,
    limiter: Arc<RateLimiter>,
}

struct RateLimiter {
    buckets: Mutex<HashMap<String, (Instant, u32)>>,
    limit: u32,
    window: Duration,
}

impl RateLimiter {
    fn new(limit: u32, window: Duration) -> Self {
        Self {
            buckets: Mutex::new(HashMap::new()),
            limit,
            window,
        }
    }

    fn check(&self, identity: &str) -> bool {
        let now = Instant::now();
        let mut buckets = match self.buckets.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        if buckets.len() > 10_000 {
            buckets.retain(|_, (started, _)| now.duration_since(*started) < self.window);
        }
        let bucket = buckets.entry(identity.to_owned()).or_insert((now, 0));
        if now.duration_since(bucket.0) >= self.window {
            *bucket = (now, 0);
        }
        if bucket.1 >= self.limit {
            return false;
        }
        bucket.1 += 1;
        true
    }
}

#[derive(Deserialize)]
struct CreateKeyRequest {
    name: String,
}

pub fn app(
    providers: Arc<ProviderRegistry>,
    keys: ApiKeyStore,
    admin_token: Option<String>,
) -> Router {
    let state = AppState {
        providers,
        keys,
        admin_token: admin_token.map(Arc::new),
        limiter: Arc::new(RateLimiter::new(60, Duration::from_secs(60))),
    };

    Router::new()
        .route("/healthz", get(health))
        .route("/readyz", get(readiness))
        .route("/v1/models", get(models))
        .route("/v1/chat/completions", post(chat_completions))
        .route("/v1/admin/keys", get(list_keys).post(create_key))
        .route("/v1/admin/keys/{id}", delete(revoke_key))
        .layer(DefaultBodyLimit::max(1_048_576))
        .with_state(state)
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok", "service": "elarumi-ai" }))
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

async fn models(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    authenticate_request(&state, &headers).await?;
    let data = state.providers.list_models().await.map_err(internal_error)?;
    Ok(Json(json!({ "object": "list", "data": data })))
}

async fn chat_completions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ChatCompletionRequest>,
) -> Result<Json<ChatCompletionResponse>, (StatusCode, Json<Value>)> {
    authenticate_request(&state, &headers).await?;
    if request.stream.unwrap_or(false) {
        return Err(api_error(
            StatusCode::NOT_IMPLEMENTED,
            "streaming_not_implemented",
            "Streaming is not enabled in this build yet.".to_owned(),
        ));
    }

    let provider = state
        .providers
        .provider_for_model(&request.model)
        .ok_or_else(|| {
            api_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "model_unavailable",
                format!(
                    "No configured provider supports model '{}'.",
                    request.model
                ),
            )
        })?;
    let response = provider.complete(request).await.map_err(internal_error)?;
    Ok(Json(response))
}

async fn create_key(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CreateKeyRequest>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    require_admin(&state, &headers)?;
    let name = request.name.trim();
    if name.is_empty() || name.len() > 80 {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "invalid_key_name",
            "Key name must contain between 1 and 80 bytes.".to_owned(),
        ));
    }

    let issued = state.keys.issue(name).await.map_err(internal_error)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": issued.record.id,
            "name": issued.record.name,
            "created_at": issued.record.created_at,
            "key": issued.secret,
            "warning": "This secret is shown once. Store it securely."
        })),
    ))
}

async fn list_keys(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    require_admin(&state, &headers)?;
    let keys = state.keys.list().await.map_err(internal_error)?;
    let data = keys
        .into_iter()
        .map(|key| {
            json!({
                "id": key.id,
                "name": key.name,
                "created_at": key.created_at,
                "revoked_at": key.revoked_at
            })
        })
        .collect::<Vec<_>>();
    Ok(Json(json!({ "data": data })))
}

async fn revoke_key(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, (StatusCode, Json<Value>)> {
    require_admin(&state, &headers)?;
    state.keys.revoke(&id).await.map_err(|error| match error {
        AuthError::NotFound => api_error(
            StatusCode::NOT_FOUND,
            "key_not_found",
            "Active API key was not found.".to_owned(),
        ),
        other => internal_error(other),
    })?;
    Ok(StatusCode::NO_CONTENT)
}

async fn authenticate_request(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<(), (StatusCode, Json<Value>)> {
    let secret = headers
        .get("x-api-key")
        .and_then(|value| value.to_str().ok());
    let Some(secret) = secret else {
        if !state.limiter.check("unauthenticated") {
            return Err(api_error(
                StatusCode::TOO_MANY_REQUESTS,
                "rate_limit_exceeded",
                "Too many unauthenticated requests.".to_owned(),
            ));
        }
        return Err(api_error(
            StatusCode::UNAUTHORIZED,
            "authentication_required",
            "A valid x-api-key header is required.".to_owned(),
        ));
    };

    match state.keys.authenticate(secret).await {
        Ok(true) => {
            let identity = format!("{:x}", Sha256::digest(secret.as_bytes()));
            if state.limiter.check(&identity) {
                Ok(())
            } else {
                Err(api_error(
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate_limit_exceeded",
                    "Request limit exceeded. Try again shortly.".to_owned(),
                ))
            }
        }
        Ok(false) => {
            if !state.limiter.check("unauthenticated") {
                return Err(api_error(
                    StatusCode::TOO_MANY_REQUESTS,
                    "rate_limit_exceeded",
                    "Too many unauthenticated requests.".to_owned(),
                ));
            }
            Err(api_error(
                StatusCode::UNAUTHORIZED,
                "invalid_api_key",
                "The supplied API key is invalid or revoked.".to_owned(),
            ))
        }
        Err(error) => Err(internal_error(error)),
    }
}

fn require_admin(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<(), (StatusCode, Json<Value>)> {
    let Some(expected) = state.admin_token.as_deref() else {
        return Err(api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "admin_disabled",
            "API-key administration is disabled because no admin token is configured."
                .to_owned(),
        ));
    };

    let supplied = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or("");
    let matches = supplied.as_bytes().len() == expected.as_bytes().len()
        && bool::from(supplied.as_bytes().ct_eq(expected.as_bytes()));

    if matches {
        Ok(())
    } else {
        Err(api_error(
            StatusCode::UNAUTHORIZED,
            "admin_authentication_required",
            "Valid administrator bearer token required.".to_owned(),
        ))
    }
}

fn api_error(
    status: StatusCode,
    kind: &str,
    message: String,
) -> (StatusCode, Json<Value>) {
    (
        status,
        Json(json!({ "error": { "type": kind, "message": message } })),
    )
}

fn internal_error(error: impl std::fmt::Display) -> (StatusCode, Json<Value>) {
    tracing::error!(error = %error, "gateway request failed");
    api_error(
        StatusCode::BAD_GATEWAY,
        "upstream_error",
        "The request could not be completed.".to_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limiter_rejects_requests_after_limit() {
        let limiter = RateLimiter::new(2, Duration::from_secs(60));
        assert!(limiter.check("client-a"));
        assert!(limiter.check("client-a"));
        assert!(!limiter.check("client-a"));
        assert!(limiter.check("client-b"));
    }
}
