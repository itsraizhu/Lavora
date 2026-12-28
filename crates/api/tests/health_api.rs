use std::env;
use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use chrono::Duration as ChronoDuration;
use http::header::{
    ACCESS_CONTROL_ALLOW_CREDENTIALS, ACCESS_CONTROL_ALLOW_ORIGIN, ACCESS_CONTROL_REQUEST_METHOD,
    ORIGIN,
};
use http::{Method, Request, StatusCode};
use serde_json::Value;
use tower::ServiceExt;

use lavora_api::{AppState, build_router};
use lavora_application::{
    ApplicationError, AuthUseCases, BoxFuture, CheckSystemHealthUseCase, DatabaseHealthPort,
    DatabaseReadiness, UserManagementUseCases,
};
use lavora_infrastructure::{
    Argon2PasswordHasher, DatabasePoolConfig, HmacSessionTokenService, PostgresAuthRepository,
    PostgresHealthAdapter, connect_postgres_pool, run_migrations,
};

const TEST_SECRET: &str = "0123456789abcdef0123456789abcdef0123456789abcdef";

struct FailingHealthPort;

impl DatabaseHealthPort for FailingHealthPort {
    fn check_readiness(&self) -> BoxFuture<'_, Result<DatabaseReadiness, ApplicationError>> {
        Box::pin(async {
            Err(ApplicationError::DatabaseUnavailable(
                "simulated outage".to_owned(),
            ))
        })
    }
}

fn test_database_url() -> Result<String, Box<dyn std::error::Error>> {
    let _ = dotenvy::from_filename("../../.env");
    let _ = dotenvy::dotenv();

    env::var("TEST_DATABASE_URL")
        .or_else(|_| env::var("DATABASE_URL"))
        .map_err(|_| "TEST_DATABASE_URL or DATABASE_URL must be set for API tests".into())
}

fn make_test_state(
    pool: sqlx::PgPool,
    health_port: Arc<dyn DatabaseHealthPort>,
) -> Result<AppState, Box<dyn std::error::Error>> {
    let auth_repo = Arc::new(PostgresAuthRepository::new(pool.clone()));
    let password_hasher = Arc::new(Argon2PasswordHasher::new()?);
    let session_tokens = Arc::new(HmacSessionTokenService::new(TEST_SECRET)?);
    let ttl_secs = 24 * 3_600;

    Ok(AppState {
        health_use_case: Arc::new(CheckSystemHealthUseCase::new(health_port)),
        auth_use_cases: Arc::new(AuthUseCases::new(
            auth_repo.clone(),
            auth_repo.clone(),
            auth_repo.clone(),
            auth_repo,
            password_hasher.clone(),
            session_tokens,
            ChronoDuration::seconds(ttl_secs),
        )),
        user_use_cases: Arc::new(UserManagementUseCases::new(
            Arc::new(PostgresAuthRepository::new(pool)),
            password_hasher,
        )),
        session_ttl_secs: ttl_secs,
        cookie_secure: false,
    })
}

#[tokio::test]
async fn health_endpoint_returns_200_with_postgres_readiness()
-> Result<(), Box<dyn std::error::Error>> {
    let pool = connect_postgres_pool(&DatabasePoolConfig {
        database_url: test_database_url()?,
        max_connections: 5,
        acquire_timeout: Duration::from_secs(5),
    })
    .await?;
    run_migrations(&pool).await?;

    let state = make_test_state(
        pool.clone(),
        Arc::new(PostgresHealthAdapter::new(pool.clone())),
    )?;
    let app = build_router(state, "http://localhost:5173")?;

    let response = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/health")
                .body(Body::empty())?,
        )
        .await?;

    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 1024 * 64).await?;
    let json: Value = serde_json::from_slice(&body)?;

    assert_eq!(json["data"]["status"], "ok");
    assert_eq!(json["data"]["service"], "lavora-api");
    assert_eq!(json["data"]["database"]["connected"], true);
    let applied = json["data"]["database"]["applied_migrations"]
        .as_i64()
        .ok_or("expected integer applied_migrations")?;
    assert!(applied >= 2);

    pool.close().await;
    Ok(())
}

#[tokio::test]
async fn health_endpoint_returns_503_when_database_is_unavailable()
-> Result<(), Box<dyn std::error::Error>> {
    let pool = connect_postgres_pool(&DatabasePoolConfig {
        database_url: test_database_url()?,
        max_connections: 2,
        acquire_timeout: Duration::from_secs(5),
    })
    .await?;
    let state = make_test_state(pool.clone(), Arc::new(FailingHealthPort))?;
    let app = build_router(state, "http://localhost:5173")?;

    let response = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/health")
                .body(Body::empty())?,
        )
        .await?;

    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = to_bytes(response.into_body(), 1024 * 64).await?;
    let json: Value = serde_json::from_slice(&body)?;

    assert_eq!(json["error"]["code"], "DATABASE_UNAVAILABLE");
    assert!(json["error"]["message"].as_str().is_some());
    pool.close().await;
    Ok(())
}

#[tokio::test]
async fn unknown_route_returns_structured_404_json_error() -> Result<(), Box<dyn std::error::Error>>
{
    let pool = connect_postgres_pool(&DatabasePoolConfig {
        database_url: test_database_url()?,
        max_connections: 2,
        acquire_timeout: Duration::from_secs(5),
    })
    .await?;
    let state = make_test_state(pool.clone(), Arc::new(FailingHealthPort))?;
    let app = build_router(state, "http://localhost:5173")?;

    let response = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/does-not-exist")
                .body(Body::empty())?,
        )
        .await?;

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let body = to_bytes(response.into_body(), 1024 * 64).await?;
    let json: Value = serde_json::from_slice(&body)?;

    assert_eq!(json["error"]["code"], "ROUTE_NOT_FOUND");
    pool.close().await;
    Ok(())
}

#[tokio::test]
async fn cors_preflight_allows_configured_frontend_origin_with_credentials()
-> Result<(), Box<dyn std::error::Error>> {
    let pool = connect_postgres_pool(&DatabasePoolConfig {
        database_url: test_database_url()?,
        max_connections: 2,
        acquire_timeout: Duration::from_secs(5),
    })
    .await?;
    let state = make_test_state(pool.clone(), Arc::new(FailingHealthPort))?;
    let app = build_router(state, "http://localhost:5173")?;

    let response = app
        .oneshot(
            Request::builder()
                .method(Method::OPTIONS)
                .uri("/api/v1/health")
                .header(ORIGIN, "http://localhost:5173")
                .header(ACCESS_CONTROL_REQUEST_METHOD, "GET")
                .body(Body::empty())?,
        )
        .await?;

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(ACCESS_CONTROL_ALLOW_ORIGIN)
            .and_then(|v| v.to_str().ok()),
        Some("http://localhost:5173")
    );
    assert_eq!(
        response
            .headers()
            .get(ACCESS_CONTROL_ALLOW_CREDENTIALS)
            .and_then(|v| v.to_str().ok()),
        Some("true")
    );
    pool.close().await;
    Ok(())
}
