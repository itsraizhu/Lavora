use axum::Json;
use axum::extract::{Extension, State};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use http::header::{SET_COOKIE, USER_AGENT};
use http::{HeaderMap, StatusCode};
use serde::{Deserialize, Serialize};

use lavora_application::{
    AuthSessionOutput, AuthenticatedPrincipal, BootstrapOwnerCommand, BootstrapStatus, LoginCommand,
};
use lavora_domain::{Business, User, UserRole};

use crate::cookies::{build_clear_session_cookie_header, build_session_cookie_header};
use crate::error::ApiError;
use crate::response::ApiSuccess;
use crate::router::AppState;

#[derive(Debug, Deserialize)]
pub struct BootstrapOwnerRequest {
    pub business_name: String,
    pub timezone: Option<String>,
    pub owner_full_name: String,
    pub owner_email: String,
    pub owner_password: String,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct UserDto {
    pub id: String,
    pub business_id: String,
    pub full_name: String,
    pub email: String,
    pub role: UserRole,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl From<&User> for UserDto {
    fn from(user: &User) -> Self {
        Self {
            id: user.id.to_string(),
            business_id: user.business_id.to_string(),
            full_name: user.full_name.clone(),
            email: user.email.clone(),
            role: user.role,
            is_active: user.is_active,
            created_at: user.created_at,
            updated_at: user.updated_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct BusinessDto {
    pub id: String,
    pub name: String,
    pub currency: String,
    pub timezone: String,
}

impl From<&Business> for BusinessDto {
    fn from(business: &Business) -> Self {
        Self {
            id: business.id.to_string(),
            name: business.name.clone(),
            currency: business.currency.as_str().to_owned(),
            timezone: business.timezone.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct AuthSessionDto {
    pub user: UserDto,
    pub business: BusinessDto,
    pub csrf_token: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct LogoutDto {
    pub logged_out: bool,
}

fn extract_user_agent(headers: &HeaderMap) -> Option<String> {
    headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.chars().take(256).collect())
}

fn build_session_response(
    status: StatusCode,
    output: &AuthSessionOutput,
    max_age_secs: i64,
    cookie_secure: bool,
) -> Response {
    let dto = AuthSessionDto {
        user: UserDto::from(&output.user),
        business: BusinessDto::from(&output.business),
        csrf_token: output.csrf_token.clone(),
        expires_at: output.expires_at,
    };

    let mut response = ApiSuccess::with_status(status, dto);
    if let Some(cookie_value) =
        build_session_cookie_header(&output.raw_session_token, max_age_secs, cookie_secure)
    {
        response.headers_mut().append(SET_COOKIE, cookie_value);
    }
    response
}

pub async fn bootstrap_status(
    State(state): State<AppState>,
) -> Result<ApiSuccess<BootstrapStatus>, ApiError> {
    let status = state.auth_use_cases.bootstrap_status().await?;
    Ok(ApiSuccess::new(status))
}

pub async fn bootstrap_owner(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<BootstrapOwnerRequest>,
) -> Result<Response, ApiError> {
    let output = state
        .auth_use_cases
        .bootstrap_owner(BootstrapOwnerCommand {
            business_name: payload.business_name,
            timezone: payload.timezone,
            owner_full_name: payload.owner_full_name,
            owner_email: payload.owner_email,
            owner_password: payload.owner_password,
            user_agent: extract_user_agent(&headers),
            ip_address: None,
        })
        .await?;

    Ok(build_session_response(
        StatusCode::CREATED,
        &output,
        state.session_ttl_secs,
        state.cookie_secure,
    ))
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<LoginRequest>,
) -> Result<Response, ApiError> {
    let output = state
        .auth_use_cases
        .login(LoginCommand {
            email: payload.email,
            password: payload.password,
            user_agent: extract_user_agent(&headers),
            ip_address: None,
        })
        .await?;

    Ok(build_session_response(
        StatusCode::OK,
        &output,
        state.session_ttl_secs,
        state.cookie_secure,
    ))
}

pub async fn me(
    Extension(principal): Extension<AuthenticatedPrincipal>,
) -> ApiSuccess<AuthSessionDto> {
    ApiSuccess::new(AuthSessionDto {
        user: UserDto::from(&principal.user),
        business: BusinessDto::from(&principal.business),
        csrf_token: principal.csrf_token,
        expires_at: principal.expires_at,
    })
}

pub async fn logout(
    State(state): State<AppState>,
    Extension(principal): Extension<AuthenticatedPrincipal>,
) -> Result<Response, ApiError> {
    state
        .auth_use_cases
        .logout(&principal.actor, principal.session_id)
        .await?;

    let mut response = ApiSuccess::new(LogoutDto { logged_out: true }).into_response();
    if let Some(clear_cookie) = build_clear_session_cookie_header(state.cookie_secure) {
        response.headers_mut().append(SET_COOKIE, clear_cookie);
    }
    Ok(response)
}
