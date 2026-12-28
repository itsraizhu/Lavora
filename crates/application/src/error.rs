use thiserror::Error;

use lavora_domain::DomainError;

#[derive(Debug, Error)]
pub enum ApplicationError {
    #[error(transparent)]
    Domain(#[from] DomainError),

    #[error("validation error: {0}")]
    Validation(String),

    #[error("authentication required: {0}")]
    Unauthorized(String),

    #[error("access forbidden: {0}")]
    Forbidden(String),

    #[error("CSRF validation failed: {0}")]
    CsrfValidationFailed(String),

    #[error("account deactivated: {0}")]
    AccountDeactivated(String),

    #[error("{resource} '{identifier}' was not found")]
    NotFound {
        resource: &'static str,
        identifier: String,
    },

    #[error("conflict: {0}")]
    Conflict(String),

    #[error("database unavailable: {0}")]
    DatabaseUnavailable(String),

    #[error("internal application error: {0}")]
    Internal(String),
}
