use std::process::ExitCode;
use std::sync::Arc;

use chrono::Duration;
use tokio::net::TcpListener;
use tracing_subscriber::{EnvFilter, fmt, prelude::*};

use lavora_api::{AppConfig, AppState, build_router};
use lavora_application::{AuthUseCases, CheckSystemHealthUseCase, UserManagementUseCases};
use lavora_infrastructure::{
    Argon2PasswordHasher, HmacSessionTokenService, PostgresAuthRepository, PostgresHealthAdapter,
    connect_postgres_pool, run_migrations,
};
use lavora_shared::{API_V1_BASE_PATH, APP_NAME};

#[tokio::main]
async fn main() -> ExitCode {
    let _ = dotenvy::dotenv();
    init_tracing();

    if let Err(err) = run_server().await {
        tracing::error!(error = %err, "{APP_NAME} API server failed to start");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

fn init_tracing() {
    let env_filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,lavora_api=debug,tower_http=info"));

    tracing_subscriber::registry()
        .with(env_filter)
        .with(fmt::layer())
        .init();
}

async fn run_server() -> Result<(), Box<dyn std::error::Error>> {
    let config = AppConfig::from_env()?;
    let pool = connect_postgres_pool(&config.database_pool_config()).await?;

    if config.run_migrations_on_startup {
        run_migrations(&pool).await?;
        tracing::info!("PostgreSQL migrations are up to date");
    }

    let db_health = Arc::new(PostgresHealthAdapter::new(pool.clone()));
    let auth_repo = Arc::new(PostgresAuthRepository::new(pool.clone()));
    let password_hasher = Arc::new(Argon2PasswordHasher::new()?);
    let session_tokens = Arc::new(HmacSessionTokenService::new(&config.session_secret)?);
    let session_ttl_secs =
        i64::try_from(config.session_ttl_hours.saturating_mul(3_600)).unwrap_or(24 * 3_600);

    let state = AppState {
        health_use_case: Arc::new(CheckSystemHealthUseCase::new(db_health)),
        auth_use_cases: Arc::new(AuthUseCases::new(
            auth_repo.clone(),
            auth_repo.clone(),
            auth_repo.clone(),
            auth_repo,
            password_hasher.clone(),
            session_tokens,
            Duration::seconds(session_ttl_secs),
        )),
        user_use_cases: Arc::new(UserManagementUseCases::new(
            Arc::new(PostgresAuthRepository::new(pool.clone())),
            password_hasher,
        )),
        session_ttl_secs,
        cookie_secure: config.cookie_secure,
    };
    let router = build_router(state, &config.frontend_origin)?;

    let bind_address = config.bind_address();
    let listener = TcpListener::bind(&bind_address).await?;

    tracing::info!(
        service = "lavora-api",
        environment = %config.env_name,
        bind_address = %bind_address,
        api_base_path = API_V1_BASE_PATH,
        frontend_origin = %config.frontend_origin,
        cookie_secure = config.cookie_secure,
        "Lavora HTTP API server listening"
    );

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    pool.close().await;
    tracing::info!("Lavora HTTP API server shut down cleanly");
    Ok(())
}

async fn shutdown_signal() {
    if let Err(err) = tokio::signal::ctrl_c().await {
        tracing::error!(error = %err, "failed to listen for Ctrl+C shutdown signal");
    }
}
