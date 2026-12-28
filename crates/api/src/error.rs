use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde_json::Value;

use lavora_application::ApplicationError;

#[derive(Debug, Serialize)]
pub struct ApiErrorBody {
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

#[derive(Debug, Serialize)]
pub struct ApiErrorEnvelope {
    pub error: ApiErrorBody,
}

#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
    details: Option<Value>,
}

impl ApiError {
    #[must_use]
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            details: None,
        }
    }

    #[must_use]
    pub fn route_not_found() -> Self {
        Self::new(
            StatusCode::NOT_FOUND,
            "ROUTE_NOT_FOUND",
            "The requested API route does not exist.",
        )
    }
}

impl From<ApplicationError> for ApiError {
    fn from(err: ApplicationError) -> Self {
        match err {
            ApplicationError::Domain(domain_err) => Self::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "DOMAIN_RULE_VIOLATION",
                domain_err.to_string(),
            ),
            ApplicationError::Validation(msg) => {
                Self::new(StatusCode::BAD_REQUEST, "VALIDATION_ERROR", msg)
            }
            ApplicationError::Unauthorized(msg) => {
                Self::new(StatusCode::UNAUTHORIZED, "UNAUTHORIZED", msg)
            }
            ApplicationError::Forbidden(msg) => Self::new(StatusCode::FORBIDDEN, "FORBIDDEN", msg),
            ApplicationError::CsrfValidationFailed(msg) => {
                Self::new(StatusCode::FORBIDDEN, "CSRF_VALIDATION_FAILED", msg)
            }
            ApplicationError::AccountDeactivated(msg) => {
                Self::new(StatusCode::FORBIDDEN, "ACCOUNT_DEACTIVATED", msg)
            }
            ApplicationError::NotFound {
                resource,
                identifier,
            } => Self::new(
                StatusCode::NOT_FOUND,
                "NOT_FOUND",
                format!("{resource} '{identifier}' was not found."),
            ),
            ApplicationError::Conflict(msg) => Self::new(StatusCode::CONFLICT, "CONFLICT", msg),
            ApplicationError::DatabaseUnavailable(msg) => {
                tracing::error!(reason = %msg, "database unavailable while handling request");
                Self::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "DATABASE_UNAVAILABLE",
                    "Database service is currently unavailable.",
                )
            }
            ApplicationError::Internal(msg) => {
                tracing::error!(reason = %msg, "internal application error");
                Self::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "An unexpected internal error occurred.",
                )
            }
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let body = ApiErrorEnvelope {
            error: ApiErrorBody {
                code: self.code,
                message: self.message,
                details: self.details,
            },
        };
        (self.status, Json(body)).into_response()
    }
}
