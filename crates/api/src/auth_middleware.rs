use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;
use http::header::{AUTHORIZATION, CACHE_CONTROL, HeaderName};
use http::{HeaderValue, Method, StatusCode};

use crate::cookies::extract_session_cookie;
use crate::error::ApiError;
use crate::router::AppState;

pub const CSRF_HEADER_NAME: &str = "x-csrf-token";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AuthTransport {
    Cookie,
    Bearer,
}

fn extract_auth_token(req: &Request) -> Option<(String, AuthTransport)> {
    if let Some(auth_header) = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        && let Some(bearer) = auth_header
            .strip_prefix("Bearer ")
            .or_else(|| auth_header.strip_prefix("bearer "))
    {
        let trimmed = bearer.trim();
        if !trimmed.is_empty() {
            return Some((trimmed.to_owned(), AuthTransport::Bearer));
        }
    }

    extract_session_cookie(req.headers()).map(|token| (token, AuthTransport::Cookie))
}

fn is_mutating_method(method: &Method) -> bool {
    matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    )
}

pub async fn require_authenticated_principal(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let Some((raw_token, transport)) = extract_auth_token(&req) else {
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "UNAUTHORIZED",
            "Authentication is required.",
        ));
    };

    let require_csrf = transport == AuthTransport::Cookie && is_mutating_method(req.method());
    let provided_csrf = req
        .headers()
        .get(CSRF_HEADER_NAME)
        .and_then(|v| v.to_str().ok());

    let principal = state
        .auth_use_cases
        .authenticate_request(&raw_token, require_csrf, provided_csrf)
        .await?;

    req.extensions_mut().insert(principal);
    Ok(next.run(req).await)
}

pub async fn security_headers_middleware(req: Request, next: Next) -> Response {
    let mut response = next.run(req).await;
    let headers = response.headers_mut();

    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        HeaderName::from_static("x-frame-options"),
        HeaderValue::from_static("DENY"),
    );
    headers.insert(
        HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));

    response
}
