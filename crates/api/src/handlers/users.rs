use std::str::FromStr;

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::response::Response;
use http::StatusCode;
use serde::Deserialize;

use lavora_application::{AuthenticatedPrincipal, CreateUserCommand, UpdateUserCommand};
use lavora_domain::{UserId, UserRole};

use crate::error::ApiError;
use crate::handlers::auth::UserDto;
use crate::response::ApiSuccess;
use crate::router::AppState;

#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    pub full_name: String,
    pub email: String,
    pub password: String,
    pub role: UserRole,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserRequest {
    pub full_name: Option<String>,
    pub role: Option<UserRole>,
    pub is_active: Option<bool>,
}

pub async fn list_users(
    State(state): State<AppState>,
    Extension(principal): Extension<AuthenticatedPrincipal>,
) -> Result<ApiSuccess<Vec<UserDto>>, ApiError> {
    let users = state.user_use_cases.list_users(&principal.actor).await?;
    let dtos = users.iter().map(UserDto::from).collect();
    Ok(ApiSuccess::new(dtos))
}

pub async fn create_user(
    State(state): State<AppState>,
    Extension(principal): Extension<AuthenticatedPrincipal>,
    Json(payload): Json<CreateUserRequest>,
) -> Result<Response, ApiError> {
    let created = state
        .user_use_cases
        .create_user(
            &principal.actor,
            CreateUserCommand {
                full_name: payload.full_name,
                email: payload.email,
                password: payload.password,
                role: payload.role,
            },
        )
        .await?;

    Ok(ApiSuccess::with_status(
        StatusCode::CREATED,
        UserDto::from(&created),
    ))
}

pub async fn update_user(
    State(state): State<AppState>,
    Extension(principal): Extension<AuthenticatedPrincipal>,
    Path(raw_user_id): Path<String>,
    Json(payload): Json<UpdateUserRequest>,
) -> Result<ApiSuccess<UserDto>, ApiError> {
    let target_user_id = UserId::from_str(&raw_user_id).map_err(|_| {
        ApiError::new(
            StatusCode::BAD_REQUEST,
            "VALIDATION_ERROR",
            "Invalid user UUID path parameter.",
        )
    })?;

    let updated = state
        .user_use_cases
        .update_user(
            &principal.actor,
            target_user_id,
            UpdateUserCommand {
                full_name: payload.full_name,
                role: payload.role,
                is_active: payload.is_active,
            },
        )
        .await?;

    Ok(ApiSuccess::new(UserDto::from(&updated)))
}
