use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::middleware;
use axum::routing::{get, patch, post};
use http::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use http::{HeaderName, HeaderValue, Method};
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use lavora_application::{
    AuthUseCases, CheckSystemHealthUseCase, SystemHealthReport, UserManagementUseCases,
};
use lavora_shared::API_V1_BASE_PATH;

use crate::auth_middleware::{
    CSRF_HEADER_NAME, require_authenticated_principal, security_headers_middleware,
};
use crate::config::ConfigError;
use crate::error::ApiError;
use crate::handlers::{auth, users};
use crate::response::ApiSuccess;

#[derive(Clone)]
pub struct AppState {
    pub health_use_case: Arc<CheckSystemHealthUseCase>,
    pub auth_use_cases: Arc<AuthUseCases>,
    pub user_use_cases: Arc<UserManagementUseCases>,
    pub session_ttl_secs: i64,
    pub cookie_secure: bool,
}

pub fn build_router(state: AppState, frontend_origin: &str) -> Result<Router, ConfigError> {
    let origin = HeaderValue::from_str(frontend_origin)
        .map_err(|_| ConfigError::InvalidFrontendOrigin(frontend_origin.to_owned()))?;

    let cors = CorsLayer::new()
        .allow_origin(origin)
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            CONTENT_TYPE,
            ACCEPT,
            AUTHORIZATION,
            HeaderName::from_static(CSRF_HEADER_NAME),
        ]);

    let public_v1 = Router::new()
        .route("/health", get(health_check))
        .route("/auth/bootstrap-status", get(auth::bootstrap_status))
        .route("/auth/bootstrap", post(auth::bootstrap_owner))
        .route("/auth/login", post(auth::login));

    let protected_v1 = Router::new()
        .route("/auth/me", get(auth::me))
        .route("/auth/logout", post(auth::logout))
        .route("/users", get(users::list_users).post(users::create_user))
        .route("/users/{id}", patch(users::update_user))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            require_authenticated_principal,
        ));

    let v1_routes = public_v1.merge(protected_v1);

    Ok(Router::new()
        .nest(API_V1_BASE_PATH, v1_routes)
        .fallback(handle_not_found)
        .layer(middleware::from_fn(security_headers_middleware))
        .layer(TraceLayer::new_for_http())
        .layer(cors)
        .with_state(state))
}

async fn health_check(
    State(state): State<AppState>,
) -> Result<ApiSuccess<SystemHealthReport>, ApiError> {
    let report = state.health_use_case.execute().await?;
    Ok(ApiSuccess::new(report))
}

async fn handle_not_found() -> ApiError {
    ApiError::route_not_found()
}
