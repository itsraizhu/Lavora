//! HTTP API crate for Lavora built on Axum, Tokio, and Tower.

pub mod auth_middleware;
pub mod config;
pub mod cookies;
pub mod error;
pub mod handlers;
pub mod response;
pub mod router;

pub use config::{AppConfig, ConfigError};
pub use error::{ApiError, ApiErrorBody, ApiErrorEnvelope};
pub use response::ApiSuccess;
pub use router::{AppState, build_router};

pub const LAYER_NAME: &str = "api";

#[must_use]
pub fn linked_layers() -> [&'static str; 4] {
    let [infrastructure, application, domain] = lavora_infrastructure::linked_layers();
    [LAYER_NAME, infrastructure, application, domain]
}

#[cfg(test)]
mod tests {
    use super::linked_layers;

    #[test]
    fn links_all_backend_layers() {
        assert_eq!(
            linked_layers(),
            ["api", "infrastructure", "application", "domain"]
        );
    }
}
