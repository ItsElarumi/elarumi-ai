//! Persistent API-key issuance, verification, and revocation.
//! Only SHA-256 digests are stored; raw keys are returned once at creation.

use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("database operation failed: {0}")]
    Database(#[from] sqlx::Error),
    #[error("API key was not found")]
    NotFound,
}

#[derive(Debug, Clone)]
pub struct ApiKeyRecord {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub revoked_at: Option<i64>,
}

pub struct IssuedApiKey {
    pub record: ApiKeyRecord,
    pub secret: String,
}

#[derive(Clone)]
pub struct ApiKeyStore {
    pool: SqlitePool,
}

impl ApiKeyStore {
    pub async fn connect(database_url: &str) -> Result<Self, AuthError> {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(if database_url == "sqlite::memory:" {
                1
            } else {
                5
            })
            .connect(database_url)
            .await?;
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS api_keys (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                key_hash TEXT NOT NULL UNIQUE,
                created_at INTEGER NOT NULL DEFAULT (unixepoch()),
                revoked_at INTEGER
            )",
        )
        .execute(&pool)
        .await?;
        Ok(Self { pool })
    }

    pub async fn issue(&self, name: &str) -> Result<IssuedApiKey, AuthError> {
        let id = Uuid::new_v4().to_string();
        let secret = format!("elarumi_{}", Uuid::new_v4().simple());
        sqlx::query("INSERT INTO api_keys (id, name, key_hash) VALUES (?, ?, ?)")
            .bind(&id)
            .bind(name)
            .bind(digest_key(&secret))
            .execute(&self.pool)
            .await?;
        Ok(IssuedApiKey {
            record: ApiKeyRecord {
                id,
                name: name.to_owned(),
                created_at: unix_time(),
                revoked_at: None,
            },
            secret,
        })
    }

    pub async fn authenticate(&self, secret: &str) -> Result<bool, AuthError> {
        let row = sqlx::query(
            "SELECT id FROM api_keys WHERE key_hash = ? AND revoked_at IS NULL",
        )
        .bind(digest_key(secret))
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.is_some())
    }

    pub async fn revoke(&self, id: &str) -> Result<(), AuthError> {
        let result = sqlx::query(
            "UPDATE api_keys SET revoked_at = unixepoch() WHERE id = ? AND revoked_at IS NULL",
        )
        .bind(id)
        .execute(&self.pool)
        .await?;
        if result.rows_affected() == 0 {
            return Err(AuthError::NotFound);
        }
        Ok(())
    }

    pub async fn list(&self) -> Result<Vec<ApiKeyRecord>, AuthError> {
        let rows = sqlx::query(
            "SELECT id, name, created_at, revoked_at FROM api_keys ORDER BY created_at DESC",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(ApiKeyRecord {
                    id: row.try_get("id")?,
                    name: row.try_get("name")?,
                    created_at: row.try_get("created_at")?,
                    revoked_at: row.try_get("revoked_at")?,
                })
            })
            .collect()
    }
}

fn digest_key(secret: &str) -> String {
    Sha256::digest(secret.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn unix_time() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn issued_key_authenticates_and_revocation_disables_it() {
        let store = ApiKeyStore::connect("sqlite::memory:").await.unwrap();
        let issued = store.issue("integration-test").await.unwrap();
        assert!(store.authenticate(&issued.secret).await.unwrap());
        store.revoke(&issued.record.id).await.unwrap();
        assert!(!store.authenticate(&issued.secret).await.unwrap());
    }
}
