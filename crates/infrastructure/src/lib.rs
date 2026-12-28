//! Infrastructure adapters and SQLx PostgreSQL persistence foundation.

use std::fmt;
use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use thiserror::Error;

use lavora_application::{ApplicationError, BoxFuture, DatabaseHealthPort, DatabaseReadiness};

pub mod postgres_auth;
pub mod security;

pub use postgres_auth::PostgresAuthRepository;
pub use security::{Argon2PasswordHasher, HmacSessionTokenService};

pub const LAYER_NAME: &str = "infrastructure";

/// Embedded SQLx migrator pointing at the workspace root `migrations/` directory.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("../../migrations");

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DatabaseConfigError {
    #[error("DATABASE_URL must not be empty")]
    EmptyUrl,

    #[error("DATABASE_URL must start with postgres:// or postgresql://")]
    InvalidScheme,

    #[error("DATABASE_URL must include a host and database name")]
    MissingAuthorityOrDatabase,
}

#[derive(Debug, Error)]
pub enum InfrastructureError {
    #[error("invalid database configuration: {0}")]
    InvalidConfig(#[from] DatabaseConfigError),

    #[error("failed to connect to PostgreSQL: {0}")]
    Connection(#[source] sqlx::Error),

    #[error("failed to apply PostgreSQL migrations: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),

    #[error("security configuration error: {0}")]
    Security(String),
}

/// Validates the PostgreSQL URL scheme and basic structure without logging credentials.
pub fn validate_postgres_url_scheme(raw_url: &str) -> Result<(), DatabaseConfigError> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Err(DatabaseConfigError::EmptyUrl);
    }

    let rest = trimmed
        .strip_prefix("postgres://")
        .or_else(|| trimmed.strip_prefix("postgresql://"))
        .ok_or(DatabaseConfigError::InvalidScheme)?;

    let Some((authority, database)) = rest.split_once('/') else {
        return Err(DatabaseConfigError::MissingAuthorityOrDatabase);
    };

    let db_name = database.split('?').next().unwrap_or_default();
    if authority.trim().is_empty() || db_name.trim().is_empty() {
        return Err(DatabaseConfigError::MissingAuthorityOrDatabase);
    }

    Ok(())
}

#[derive(Clone)]
pub struct DatabasePoolConfig {
    pub database_url: String,
    pub max_connections: u32,
    pub acquire_timeout: Duration,
}

impl fmt::Debug for DatabasePoolConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DatabasePoolConfig")
            .field("database_url", &"[REDACTED]")
            .field("max_connections", &self.max_connections)
            .field("acquire_timeout", &self.acquire_timeout)
            .finish()
    }
}

pub async fn connect_postgres_pool(
    config: &DatabasePoolConfig,
) -> Result<PgPool, InfrastructureError> {
    validate_postgres_url_scheme(&config.database_url)?;

    let pool = PgPoolOptions::new()
        .max_connections(config.max_connections.max(1))
        .acquire_timeout(config.acquire_timeout)
        .connect(&config.database_url)
        .await
        .map_err(InfrastructureError::Connection)?;

    Ok(pool)
}

pub async fn run_migrations(pool: &PgPool) -> Result<(), InfrastructureError> {
    MIGRATOR.run(pool).await?;
    Ok(())
}

#[derive(Clone)]
pub struct PostgresHealthAdapter {
    pool: PgPool,
}

impl PostgresHealthAdapter {
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl DatabaseHealthPort for PostgresHealthAdapter {
    fn check_readiness(&self) -> BoxFuture<'_, Result<DatabaseReadiness, ApplicationError>> {
        let pool = self.pool.clone();
        Box::pin(async move {
            sqlx::query_scalar::<_, i32>("SELECT 1")
                .fetch_one(&pool)
                .await
                .map_err(|err| {
                    tracing::error!(error = %err, "PostgreSQL liveness query failed");
                    ApplicationError::DatabaseUnavailable(
                        "PostgreSQL connectivity check failed".to_owned(),
                    )
                })?;

            let applied_migrations = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*)::BIGINT FROM _sqlx_migrations WHERE success = TRUE",
            )
            .fetch_one(&pool)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "PostgreSQL migration status query failed");
                ApplicationError::DatabaseUnavailable(
                    "PostgreSQL migration readiness check failed".to_owned(),
                )
            })?;

            Ok(DatabaseReadiness {
                connected: true,
                applied_migrations,
            })
        })
    }
}

#[must_use]
pub fn linked_layers() -> [&'static str; 3] {
    let [application, domain] = lavora_application::linked_layers();
    [LAYER_NAME, application, domain]
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{
        DatabaseConfigError, DatabasePoolConfig, linked_layers, validate_postgres_url_scheme,
    };

    #[test]
    fn infrastructure_links_application_and_domain() {
        assert_eq!(linked_layers(), ["infrastructure", "application", "domain"]);
    }

    #[test]
    fn accepts_valid_postgres_urls() {
        assert_eq!(
            validate_postgres_url_scheme("postgres://lavora_user:secret@127.0.0.1:5432/lavora_dev"),
            Ok(())
        );
        assert_eq!(
            validate_postgres_url_scheme(
                "postgresql://lavora_user:secret@localhost:5432/lavora_dev?sslmode=disable"
            ),
            Ok(())
        );
    }

    #[test]
    fn rejects_invalid_postgres_urls() {
        assert_eq!(
            validate_postgres_url_scheme(""),
            Err(DatabaseConfigError::EmptyUrl)
        );
        assert_eq!(
            validate_postgres_url_scheme("mysql://user:pass@localhost:3306/db"),
            Err(DatabaseConfigError::InvalidScheme)
        );
        assert_eq!(
            validate_postgres_url_scheme("postgres://localhost:5432/"),
            Err(DatabaseConfigError::MissingAuthorityOrDatabase)
        );
    }

    #[test]
    fn debug_redacts_database_url() {
        let cfg = DatabasePoolConfig {
            database_url: "postgres://user:super_secret_pw@127.0.0.1:5432/lavora_dev".to_owned(),
            max_connections: 5,
            acquire_timeout: Duration::from_secs(5),
        };
        let rendered = format!("{cfg:?}");
        assert!(rendered.contains("[REDACTED]"));
        assert!(!rendered.contains("super_secret_pw"));
    }
}
