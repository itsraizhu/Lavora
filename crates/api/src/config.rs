use std::env;
use std::fmt;
use std::time::Duration;

use http::HeaderValue;
use thiserror::Error;

use lavora_infrastructure::{
    DatabaseConfigError, DatabasePoolConfig, validate_postgres_url_scheme,
};

const DEFAULT_ENV: &str = "development";
const DEFAULT_API_HOST: &str = "127.0.0.1";
const DEFAULT_API_PORT: u16 = 8080;
const DEFAULT_FRONTEND_ORIGIN: &str = "http://localhost:5173";
const DEFAULT_DB_MAX_CONNECTIONS: u32 = 10;
const DEFAULT_DB_ACQUIRE_TIMEOUT_SECS: u64 = 5;
const DEFAULT_SESSION_TTL_HOURS: u64 = 24;
const MAX_SESSION_TTL_HOURS: u64 = 720;
const MIN_SESSION_SECRET_LEN: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfigError {
    #[error("API_PORT must be a valid TCP port (1-65535), got '{0}'")]
    InvalidPort(String),

    #[error("DB_MAX_CONNECTIONS must be a positive integer, got '{0}'")]
    InvalidMaxConnections(String),

    #[error("DB_ACQUIRE_TIMEOUT_SECS must be a positive integer, got '{0}'")]
    InvalidAcquireTimeout(String),

    #[error("RUN_MIGRATIONS_ON_STARTUP must be 'true' or 'false', got '{0}'")]
    InvalidMigrationsToggle(String),

    #[error("COOKIE_SECURE must be 'true' or 'false', got '{0}'")]
    InvalidCookieSecureToggle(String),

    #[error("SESSION_TTL_HOURS must be between 1 and {MAX_SESSION_TTL_HOURS}, got '{0}'")]
    InvalidSessionTtlHours(String),

    #[error("SESSION_SECRET is required and must be at least {MIN_SESSION_SECRET_LEN} bytes")]
    InvalidSessionSecret,

    #[error("FRONTEND_ORIGIN is not a valid HTTP header value: '{0}'")]
    InvalidFrontendOrigin(String),

    #[error("DATABASE_URL is required")]
    MissingDatabaseUrl,

    #[error("invalid database configuration: {0}")]
    InvalidDatabaseUrl(#[from] DatabaseConfigError),
}

#[derive(Clone, PartialEq, Eq)]
pub struct AppConfig {
    pub env_name: String,
    pub api_host: String,
    pub api_port: u16,
    pub frontend_origin: String,
    pub database_url: String,
    pub db_max_connections: u32,
    pub db_acquire_timeout_secs: u64,
    pub run_migrations_on_startup: bool,
    pub session_secret: String,
    pub session_ttl_hours: u64,
    pub cookie_secure: bool,
}

impl fmt::Debug for AppConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppConfig")
            .field("env_name", &self.env_name)
            .field("api_host", &self.api_host)
            .field("api_port", &self.api_port)
            .field("frontend_origin", &self.frontend_origin)
            .field("database_url", &"[REDACTED]")
            .field("db_max_connections", &self.db_max_connections)
            .field("db_acquire_timeout_secs", &self.db_acquire_timeout_secs)
            .field("run_migrations_on_startup", &self.run_migrations_on_startup)
            .field("session_secret", &"[REDACTED]")
            .field("session_ttl_hours", &self.session_ttl_hours)
            .field("cookie_secure", &self.cookie_secure)
            .finish()
    }
}

impl AppConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|key| env::var(key).ok())
    }

    pub fn from_lookup<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let env_name = lookup("LAVORA_ENV")
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_ENV.to_owned());

        let api_host = lookup("API_HOST")
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_API_HOST.to_owned());

        let api_port = match lookup("API_PORT") {
            Some(raw_port) if !raw_port.trim().is_empty() => {
                let parsed = raw_port
                    .trim()
                    .parse::<u16>()
                    .map_err(|_| ConfigError::InvalidPort(raw_port.clone()))?;
                if parsed == 0 {
                    return Err(ConfigError::InvalidPort(raw_port));
                }
                parsed
            }
            _ => DEFAULT_API_PORT,
        };

        let frontend_origin = lookup("FRONTEND_ORIGIN")
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_FRONTEND_ORIGIN.to_owned());
        HeaderValue::from_str(&frontend_origin)
            .map_err(|_| ConfigError::InvalidFrontendOrigin(frontend_origin.clone()))?;

        let database_url = lookup("DATABASE_URL")
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .ok_or(ConfigError::MissingDatabaseUrl)?;
        validate_postgres_url_scheme(&database_url)?;

        let db_max_connections = match lookup("DB_MAX_CONNECTIONS") {
            Some(raw) if !raw.trim().is_empty() => {
                let parsed = raw
                    .trim()
                    .parse::<u32>()
                    .map_err(|_| ConfigError::InvalidMaxConnections(raw.clone()))?;
                if parsed == 0 {
                    return Err(ConfigError::InvalidMaxConnections(raw));
                }
                parsed
            }
            _ => DEFAULT_DB_MAX_CONNECTIONS,
        };

        let db_acquire_timeout_secs = match lookup("DB_ACQUIRE_TIMEOUT_SECS") {
            Some(raw) if !raw.trim().is_empty() => {
                let parsed = raw
                    .trim()
                    .parse::<u64>()
                    .map_err(|_| ConfigError::InvalidAcquireTimeout(raw.clone()))?;
                if parsed == 0 {
                    return Err(ConfigError::InvalidAcquireTimeout(raw));
                }
                parsed
            }
            _ => DEFAULT_DB_ACQUIRE_TIMEOUT_SECS,
        };

        let run_migrations_on_startup = match lookup("RUN_MIGRATIONS_ON_STARTUP") {
            Some(raw) if !raw.trim().is_empty() => match raw.trim().to_ascii_lowercase().as_str() {
                "true" | "1" => true,
                "false" | "0" => false,
                _ => return Err(ConfigError::InvalidMigrationsToggle(raw)),
            },
            _ => true,
        };

        let session_secret = lookup("SESSION_SECRET")
            .map(|v| v.trim().to_owned())
            .filter(|v| v.len() >= MIN_SESSION_SECRET_LEN)
            .ok_or(ConfigError::InvalidSessionSecret)?;

        let session_ttl_hours = match lookup("SESSION_TTL_HOURS") {
            Some(raw) if !raw.trim().is_empty() => {
                let parsed = raw
                    .trim()
                    .parse::<u64>()
                    .map_err(|_| ConfigError::InvalidSessionTtlHours(raw.clone()))?;
                if parsed == 0 || parsed > MAX_SESSION_TTL_HOURS {
                    return Err(ConfigError::InvalidSessionTtlHours(raw));
                }
                parsed
            }
            _ => DEFAULT_SESSION_TTL_HOURS,
        };

        let default_cookie_secure = !matches!(
            env_name.to_ascii_lowercase().as_str(),
            "development" | "test"
        );
        let cookie_secure = match lookup("COOKIE_SECURE") {
            Some(raw) if !raw.trim().is_empty() => match raw.trim().to_ascii_lowercase().as_str() {
                "true" | "1" => true,
                "false" | "0" => false,
                _ => return Err(ConfigError::InvalidCookieSecureToggle(raw)),
            },
            _ => default_cookie_secure,
        };

        Ok(Self {
            env_name,
            api_host,
            api_port,
            frontend_origin,
            database_url,
            db_max_connections,
            db_acquire_timeout_secs,
            run_migrations_on_startup,
            session_secret,
            session_ttl_hours,
            cookie_secure,
        })
    }

    #[must_use]
    pub fn bind_address(&self) -> String {
        format!("{}:{}", self.api_host, self.api_port)
    }

    #[must_use]
    pub fn database_pool_config(&self) -> DatabasePoolConfig {
        DatabasePoolConfig {
            database_url: self.database_url.clone(),
            max_connections: self.db_max_connections,
            acquire_timeout: Duration::from_secs(self.db_acquire_timeout_secs),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AppConfig, ConfigError};
    use lavora_infrastructure::DatabaseConfigError;

    const TEST_SECRET: &str = "0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn requires_database_url_and_session_secret_with_redacted_debug() -> Result<(), ConfigError> {
        assert_eq!(
            AppConfig::from_lookup(|_| None),
            Err(ConfigError::MissingDatabaseUrl)
        );
        assert_eq!(
            AppConfig::from_lookup(|key| match key {
                "DATABASE_URL" => Some("postgres://u:p@127.0.0.1:5432/db".to_owned()),
                "SESSION_SECRET" => Some("short".to_owned()),
                _ => None,
            }),
            Err(ConfigError::InvalidSessionSecret)
        );

        let config = AppConfig::from_lookup(|key| match key {
            "DATABASE_URL" => {
                Some("postgres://lavora_user:super_secret@127.0.0.1:5432/lavora_dev".to_owned())
            }
            "SESSION_SECRET" => Some(TEST_SECRET.to_owned()),
            _ => None,
        })?;

        assert_eq!(config.env_name, "development");
        assert_eq!(config.bind_address(), "127.0.0.1:8080");
        assert_eq!(config.session_ttl_hours, 24);
        assert!(!config.cookie_secure);

        let debug_repr = format!("{config:?}");
        assert!(debug_repr.contains("[REDACTED]"));
        assert!(!debug_repr.contains("super_secret"));
        assert!(!debug_repr.contains(TEST_SECRET));
        Ok(())
    }

    #[test]
    fn rejects_invalid_port_and_database_scheme() {
        let bad_port = AppConfig::from_lookup(|key| match key {
            "API_PORT" => Some("0".to_owned()),
            "DATABASE_URL" => Some("postgres://u:p@127.0.0.1:5432/db".to_owned()),
            "SESSION_SECRET" => Some(TEST_SECRET.to_owned()),
            _ => None,
        });
        assert_eq!(bad_port, Err(ConfigError::InvalidPort("0".to_owned())));

        let bad_db = AppConfig::from_lookup(|key| match key {
            "DATABASE_URL" => Some("http://invalid".to_owned()),
            "SESSION_SECRET" => Some(TEST_SECRET.to_owned()),
            _ => None,
        });
        assert_eq!(
            bad_db,
            Err(ConfigError::InvalidDatabaseUrl(
                DatabaseConfigError::InvalidScheme
            ))
        );
    }
}
