use std::env;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::{Body, to_bytes};
use chrono::Duration as ChronoDuration;
use http::header::{AUTHORIZATION, CONTENT_TYPE, COOKIE, SET_COOKIE};
use http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt;
use uuid::Uuid;

use lavora_api::{AppState, build_router};
use lavora_application::{AuthUseCases, CheckSystemHealthUseCase, UserManagementUseCases};
use lavora_infrastructure::{
    Argon2PasswordHasher, HmacSessionTokenService, PostgresAuthRepository, PostgresHealthAdapter,
    run_migrations,
};

const TEST_SECRET: &str = "0123456789abcdef0123456789abcdef0123456789abcdef";

fn test_database_url() -> Result<String, Box<dyn std::error::Error>> {
    let _ = dotenvy::from_filename("../../.env");
    let _ = dotenvy::dotenv();

    env::var("TEST_DATABASE_URL")
        .or_else(|_| env::var("DATABASE_URL"))
        .map_err(|_| "TEST_DATABASE_URL or DATABASE_URL must be set for auth tests".into())
}

struct IsolatedTestApp {
    schema_name: String,
    admin_pool: sqlx::PgPool,
    pool: sqlx::PgPool,
    router: Router,
}

impl IsolatedTestApp {
    async fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let url = test_database_url()?;
        let schema_name = format!("test_auth_{}", Uuid::now_v7().simple());

        let admin_pool = PgPoolOptions::new()
            .max_connections(2)
            .acquire_timeout(Duration::from_secs(5))
            .connect(&url)
            .await?;

        sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE SCHEMA \"{schema_name}\""
        )))
        .execute(&admin_pool)
        .await?;

        let schema_for_hook = schema_name.clone();
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(5))
            .after_connect(move |conn, _meta| {
                let schema = schema_for_hook.clone();
                Box::pin(async move {
                    sqlx::query(sqlx::AssertSqlSafe(format!(
                        "SET search_path TO \"{schema}\""
                    )))
                    .execute(conn)
                    .await?;
                    Ok(())
                })
            })
            .connect(&url)
            .await?;

        run_migrations(&pool).await?;

        let auth_repo = Arc::new(PostgresAuthRepository::new(pool.clone()));
        let password_hasher = Arc::new(Argon2PasswordHasher::new()?);
        let session_tokens = Arc::new(HmacSessionTokenService::new(TEST_SECRET)?);
        let ttl_secs = 24 * 3_600;

        let state = AppState {
            health_use_case: Arc::new(CheckSystemHealthUseCase::new(Arc::new(
                PostgresHealthAdapter::new(pool.clone()),
            ))),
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
                Arc::new(PostgresAuthRepository::new(pool.clone())),
                password_hasher,
            )),
            session_ttl_secs: ttl_secs,
            cookie_secure: false,
        };

        let router = build_router(state, "http://localhost:5173")?;

        Ok(Self {
            schema_name,
            admin_pool,
            pool,
            router,
        })
    }

    async fn send(
        &self,
        request: Request<Body>,
    ) -> Result<(StatusCode, http::HeaderMap, Value), Box<dyn std::error::Error>> {
        let response = self.router.clone().oneshot(request).await?;
        let status = response.status();
        let headers = response.headers().clone();
        let body = to_bytes(response.into_body(), 1024 * 128).await?;
        let json: Value = serde_json::from_slice(&body)?;
        Ok((status, headers, json))
    }

    async fn cleanup(self) -> Result<(), Box<dyn std::error::Error>> {
        self.pool.close().await;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DROP SCHEMA IF EXISTS \"{}\" CASCADE",
            self.schema_name
        )))
        .execute(&self.admin_pool)
        .await?;
        self.admin_pool.close().await;
        Ok(())
    }
}

fn extract_cookie_token(
    headers: &http::HeaderMap,
) -> Result<(String, String), Box<dyn std::error::Error>> {
    let set_cookie = headers
        .get(SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .ok_or("missing Set-Cookie header")?
        .to_owned();
    let cookie_pair = set_cookie
        .split(';')
        .next()
        .ok_or("malformed Set-Cookie header")?;
    let token = cookie_pair
        .strip_prefix("lavora_session=")
        .ok_or("missing lavora_session prefix")?
        .to_owned();
    Ok((token, set_cookie))
}

#[tokio::test]
async fn bootstrap_login_me_csrf_and_logout_lifecycle() -> Result<(), Box<dyn std::error::Error>> {
    let app = IsolatedTestApp::new().await?;

    // 1. Initial bootstrap status must be false.
    let (status, _, body) = app
        .send(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/auth/bootstrap-status")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["initialized"], false);

    // 2. Bootstrap initial business & owner.
    let bootstrap_payload = json!({
        "business_name": "Laundry Bersih Jaya",
        "timezone": "Asia/Makassar",
        "owner_full_name": "Rina Pemilik",
        "owner_email": "Owner@BersihJaya.ID",
        "owner_password": "OwnerStrongPassword123"
    });
    let (status, headers, body) = app
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/bootstrap")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(bootstrap_payload.to_string()))?,
        )
        .await?;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["data"]["user"]["email"], "owner@bersihjaya.id");
    assert_eq!(body["data"]["user"]["role"], "owner");
    assert!(body["data"]["user"].get("password_hash").is_none());

    let (raw_token, set_cookie) = extract_cookie_token(&headers)?;
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Lax"));
    assert!(set_cookie.contains("Path=/"));

    // Verify DB stores Argon2id hash & SHA-256 token hash (never raw password or raw token).
    let stored_pw_hash: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE email = 'owner@bersihjaya.id'")
            .fetch_one(&app.pool)
            .await?;
    assert!(stored_pw_hash.starts_with("$argon2id$v=19$"));
    assert_ne!(stored_pw_hash, "OwnerStrongPassword123");

    let stored_token_hash: String =
        sqlx::query_scalar("SELECT token_hash FROM user_sessions LIMIT 1")
            .fetch_one(&app.pool)
            .await?;
    assert_eq!(stored_token_hash.len(), 64);
    assert_ne!(stored_token_hash, raw_token);

    // 3. Second bootstrap attempt must be permanently rejected with 409 Conflict.
    let (status, _, body) = app
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/bootstrap")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(bootstrap_payload.to_string()))?,
        )
        .await?;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "CONFLICT");

    // 4. Unauthenticated /auth/me fails with 401.
    let (status, _, body) = app
        .send(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/auth/me")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body["error"]["code"], "UNAUTHORIZED");

    // 5. Wrong password and unknown email both return identical 401 UNAUTHORIZED.
    for (email, pwd) in [
        ("owner@bersihjaya.id", "WrongPassword123"),
        ("unknown@bersihjaya.id", "WrongPassword123"),
    ] {
        let (status, _, body) = app
            .send(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/auth/login")
                    .header(CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({ "email": email, "password": pwd }).to_string(),
                    ))?,
            )
            .await?;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["error"]["code"], "UNAUTHORIZED");
    }

    // 6. Authenticated /auth/me restores user & csrf_token.
    let (status, _, body) = app
        .send(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/auth/me")
                .header(COOKIE, format!("lavora_session={raw_token}"))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(status, StatusCode::OK);
    let csrf_token = body["data"]["csrf_token"]
        .as_str()
        .ok_or("missing csrf_token in /auth/me")?
        .to_owned();

    // 7. Cookie-authenticated logout without X-CSRF-Token must fail with 403 CSRF_VALIDATION_FAILED.
    let (status, _, body) = app
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/logout")
                .header(COOKIE, format!("lavora_session={raw_token}"))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "CSRF_VALIDATION_FAILED");

    // 8. Logout with valid X-CSRF-Token succeeds and immediately revokes the session.
    let (status, headers, body) = app
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/logout")
                .header(COOKIE, format!("lavora_session={raw_token}"))
                .header("x-csrf-token", &csrf_token)
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["logged_out"], true);
    let clear_cookie = headers
        .get(SET_COOKIE)
        .and_then(|v| v.to_str().ok())
        .ok_or("missing clearing Set-Cookie")?;
    assert!(clear_cookie.contains("Max-Age=0"));

    // Reusing old cookie must now fail with 401.
    let (status, _, _) = app
        .send(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/auth/me")
                .header(COOKIE, format!("lavora_session={raw_token}"))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    app.cleanup().await?;
    Ok(())
}

#[tokio::test]
async fn owner_staff_rbac_self_lockout_and_deactivation_revocation()
-> Result<(), Box<dyn std::error::Error>> {
    let app = IsolatedTestApp::new().await?;

    // Bootstrap owner.
    let (status, headers, body) = app
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/bootstrap")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "business_name": "Laundry Rapih",
                        "owner_full_name": "Andi Owner",
                        "owner_email": "owner@rapih.id",
                        "owner_password": "OwnerPassword123"
                    })
                    .to_string(),
                ))?,
        )
        .await?;
    assert_eq!(status, StatusCode::CREATED);
    let owner_id = body["data"]["user"]["id"]
        .as_str()
        .ok_or("missing owner id")?
        .to_owned();
    let owner_csrf = body["data"]["csrf_token"]
        .as_str()
        .ok_or("missing owner csrf")?
        .to_owned();
    let (owner_token, _) = extract_cookie_token(&headers)?;

    // Owner creates staff account (with CSRF token).
    let (status, _, body) = app
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/users")
                .header(CONTENT_TYPE, "application/json")
                .header(COOKIE, format!("lavora_session={owner_token}"))
                .header("x-csrf-token", &owner_csrf)
                .body(Body::from(
                    json!({
                        "full_name": "Dewi Kasir",
                        "email": "staff@rapih.id",
                        "password": "StaffPassword123",
                        "role": "staff"
                    })
                    .to_string(),
                ))?,
        )
        .await?;
    assert_eq!(status, StatusCode::CREATED);
    let staff_id = body["data"]["id"]
        .as_str()
        .ok_or("missing staff id")?
        .to_owned();
    assert_eq!(body["data"]["role"], "staff");
    assert!(body["data"].get("password_hash").is_none());

    // Staff logs in.
    let (status, staff_headers, staff_body) = app
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/login")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "email": "staff@rapih.id",
                        "password": "StaffPassword123"
                    })
                    .to_string(),
                ))?,
        )
        .await?;
    assert_eq!(status, StatusCode::OK);
    let (staff_token, _) = extract_cookie_token(&staff_headers)?;
    let staff_csrf = staff_body["data"]["csrf_token"]
        .as_str()
        .ok_or("missing staff csrf")?
        .to_owned();

    // Staff must be rejected from owner-only user management routes with 403 FORBIDDEN.
    let (status, _, body) = app
        .send(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/users")
                .header(COOKIE, format!("lavora_session={staff_token}"))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "FORBIDDEN");

    let (status, _, body) = app
        .send(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/users/{owner_id}"))
                .header(CONTENT_TYPE, "application/json")
                .header(COOKIE, format!("lavora_session={staff_token}"))
                .header("x-csrf-token", &staff_csrf)
                .body(Body::from(json!({ "is_active": false }).to_string()))?,
        )
        .await?;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "FORBIDDEN");

    // Owner cannot deactivate or demote themselves (422 DOMAIN_RULE_VIOLATION).
    let (status, _, body) = app
        .send(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/users/{owner_id}"))
                .header(CONTENT_TYPE, "application/json")
                .header(COOKIE, format!("lavora_session={owner_token}"))
                .header("x-csrf-token", &owner_csrf)
                .body(Body::from(json!({ "is_active": false }).to_string()))?,
        )
        .await?;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "DOMAIN_RULE_VIOLATION");

    // Owner deactivates staff -> immediately revokes staff's active session.
    let (status, _, body) = app
        .send(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/users/{staff_id}"))
                .header(CONTENT_TYPE, "application/json")
                .header(COOKIE, format!("lavora_session={owner_token}"))
                .header("x-csrf-token", &owner_csrf)
                .body(Body::from(json!({ "is_active": false }).to_string()))?,
        )
        .await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["is_active"], false);

    // Staff's existing cookie is immediately rejected.
    let (status, _, _) = app
        .send(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/auth/me")
                .header(COOKIE, format!("lavora_session={staff_token}"))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Staff attempting a fresh login with valid password is rejected with 403 ACCOUNT_DEACTIVATED.
    let (status, _, body) = app
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/login")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "email": "staff@rapih.id",
                        "password": "StaffPassword123"
                    })
                    .to_string(),
                ))?,
        )
        .await?;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "ACCOUNT_DEACTIVATED");

    app.cleanup().await?;
    Ok(())
}

#[tokio::test]
async fn bearer_native_client_and_cross_business_tenant_isolation()
-> Result<(), Box<dyn std::error::Error>> {
    let app = IsolatedTestApp::new().await?;

    // Bootstrap Business A.
    let (status, headers, _) = app
        .send(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/bootstrap")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "business_name": "Laundry A",
                        "owner_full_name": "Owner A",
                        "owner_email": "owner-a@example.id",
                        "owner_password": "OwnerAPassword123"
                    })
                    .to_string(),
                ))?,
        )
        .await?;
    assert_eq!(status, StatusCode::CREATED);
    let (owner_a_token, _) = extract_cookie_token(&headers)?;

    // Insert an independent Business B + User B directly in DB to verify tenant isolation.
    let biz_b = Uuid::now_v7();
    let user_b = Uuid::now_v7();
    sqlx::query("INSERT INTO businesses (id, name) VALUES ($1, 'Laundry B')")
        .bind(biz_b)
        .execute(&app.pool)
        .await?;
    sqlx::query(
        "INSERT INTO users (id, business_id, full_name, email, password_hash, role)
         VALUES ($1, $2, 'Owner B', 'owner-b@example.id', '$argon2id$v=19$placeholder', 'owner')",
    )
    .bind(user_b)
    .bind(biz_b)
    .execute(&app.pool)
    .await?;

    // Business A Owner uses Authorization: Bearer (future Tauri native client pattern).
    let (status, _, body) = app
        .send(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/users")
                .header(AUTHORIZATION, format!("Bearer {owner_a_token}"))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(status, StatusCode::OK);
    let users = body["data"].as_array().ok_or("expected users array")?;
    assert_eq!(users.len(), 1);
    assert_eq!(users[0]["email"], "owner-a@example.id");

    // Business A Owner attempting to modify User B must receive 404 NOT_FOUND.
    let (status, _, body) = app
        .send(
            Request::builder()
                .method(Method::PATCH)
                .uri(format!("/api/v1/users/{user_b}"))
                .header(CONTENT_TYPE, "application/json")
                .header(AUTHORIZATION, format!("Bearer {owner_a_token}"))
                .body(Body::from(json!({ "is_active": false }).to_string()))?,
        )
        .await?;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "NOT_FOUND");

    app.cleanup().await?;
    Ok(())
}
