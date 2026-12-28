use std::str::FromStr;

use chrono::{DateTime, Utc};
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

use lavora_application::{
    ApplicationError, AuditLogRepository, AuthBootstrapRepository, AuthenticatedSessionRecord,
    BoxFuture, BusinessRepository, SessionRepository, UserRepository,
};
use lavora_domain::{
    AuditLog, AuthSession, Business, BusinessId, CurrencyCode, SessionId, User, UserId, UserRole,
};

const BOOTSTRAP_ADVISORY_LOCK_KEY: i64 = 7_182_901;

#[derive(Clone)]
pub struct PostgresAuthRepository {
    pool: PgPool,
}

impl PostgresAuthRepository {
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn map_sqlx_error(err: sqlx::Error, context: &str) -> ApplicationError {
    if let sqlx::Error::Database(ref db_err) = err
        && db_err.code().as_deref() == Some("23505")
    {
        return ApplicationError::Conflict(format!("{context}: duplicate record already exists"));
    }
    tracing::error!(error = %err, context = context, "PostgreSQL query error");
    ApplicationError::Internal(format!("{context} failed"))
}

async fn insert_audit_tx(
    tx: &mut Transaction<'_, Postgres>,
    entry: &AuditLog,
) -> Result<(), ApplicationError> {
    sqlx::query(
        "INSERT INTO audit_logs (id, business_id, actor_user_id, entity_type, entity_id, action, metadata, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(entry.id.as_uuid())
    .bind(entry.business_id.as_uuid())
    .bind(entry.actor_user_id.map(UserId::as_uuid))
    .bind(&entry.entity_type)
    .bind(&entry.entity_id)
    .bind(&entry.action)
    .bind(&entry.metadata)
    .bind(entry.created_at)
    .execute(&mut **tx)
    .await
    .map_err(|err| map_sqlx_error(err, "insert audit log"))?;
    Ok(())
}

fn parse_user_row(row: &sqlx::postgres::PgRow) -> Result<User, ApplicationError> {
    let role_raw: String = row
        .try_get("role")
        .map_err(|err| map_sqlx_error(err, "read user role"))?;
    let role = UserRole::from_str(&role_raw)?;

    Ok(User {
        id: UserId::from_uuid(
            row.try_get::<Uuid, _>("id")
                .map_err(|err| map_sqlx_error(err, "read user id"))?,
        ),
        business_id: BusinessId::from_uuid(
            row.try_get::<Uuid, _>("business_id")
                .map_err(|err| map_sqlx_error(err, "read user business_id"))?,
        ),
        full_name: row
            .try_get("full_name")
            .map_err(|err| map_sqlx_error(err, "read user full_name"))?,
        email: row
            .try_get("email")
            .map_err(|err| map_sqlx_error(err, "read user email"))?,
        password_hash: row
            .try_get("password_hash")
            .map_err(|err| map_sqlx_error(err, "read user password_hash"))?,
        role,
        is_active: row
            .try_get("is_active")
            .map_err(|err| map_sqlx_error(err, "read user is_active"))?,
        created_at: row
            .try_get("created_at")
            .map_err(|err| map_sqlx_error(err, "read user created_at"))?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|err| map_sqlx_error(err, "read user updated_at"))?,
    })
}

fn parse_business_row(row: &sqlx::postgres::PgRow) -> Result<Business, ApplicationError> {
    let currency_raw: String = row
        .try_get("currency_code")
        .map_err(|err| map_sqlx_error(err, "read business currency_code"))?;
    let currency = CurrencyCode::from_str(&currency_raw)?;

    Ok(Business {
        id: BusinessId::from_uuid(
            row.try_get::<Uuid, _>("id")
                .map_err(|err| map_sqlx_error(err, "read business id"))?,
        ),
        name: row
            .try_get("name")
            .map_err(|err| map_sqlx_error(err, "read business name"))?,
        phone: row
            .try_get("phone")
            .map_err(|err| map_sqlx_error(err, "read business phone"))?,
        address: row
            .try_get("address")
            .map_err(|err| map_sqlx_error(err, "read business address"))?,
        currency,
        timezone: row
            .try_get("timezone")
            .map_err(|err| map_sqlx_error(err, "read business timezone"))?,
        receipt_footer: row
            .try_get("receipt_footer")
            .map_err(|err| map_sqlx_error(err, "read business receipt_footer"))?,
        created_at: row
            .try_get("created_at")
            .map_err(|err| map_sqlx_error(err, "read business created_at"))?,
        updated_at: row
            .try_get("updated_at")
            .map_err(|err| map_sqlx_error(err, "read business updated_at"))?,
    })
}

impl AuthBootstrapRepository for PostgresAuthRepository {
    fn is_initialized(&self) -> BoxFuture<'_, Result<bool, ApplicationError>> {
        let pool = self.pool.clone();
        Box::pin(async move {
            sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM users)")
                .fetch_one(&pool)
                .await
                .map_err(|err| map_sqlx_error(err, "check bootstrap status"))
        })
    }

    fn bootstrap_initial_owner<'a>(
        &'a self,
        business: &'a Business,
        owner: &'a User,
        session: &'a AuthSession,
        audit: &'a AuditLog,
    ) -> BoxFuture<'a, Result<(), ApplicationError>> {
        let pool = self.pool.clone();
        Box::pin(async move {
            let mut tx = pool
                .begin()
                .await
                .map_err(|err| map_sqlx_error(err, "begin bootstrap transaction"))?;

            sqlx::query("SELECT pg_advisory_xact_lock($1)")
                .bind(BOOTSTRAP_ADVISORY_LOCK_KEY)
                .execute(&mut *tx)
                .await
                .map_err(|err| map_sqlx_error(err, "acquire bootstrap advisory lock"))?;

            let already_initialized =
                sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM users)")
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(|err| map_sqlx_error(err, "check bootstrap lock state"))?;

            if already_initialized {
                return Err(ApplicationError::Conflict(
                    "Initial owner bootstrap has already been completed.".to_owned(),
                ));
            }

            sqlx::query(
                "INSERT INTO businesses (id, name, phone, address, currency_code, timezone, receipt_footer, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(business.id.as_uuid())
            .bind(&business.name)
            .bind(&business.phone)
            .bind(&business.address)
            .bind(business.currency.as_str())
            .bind(&business.timezone)
            .bind(&business.receipt_footer)
            .bind(business.created_at)
            .bind(business.updated_at)
            .execute(&mut *tx)
            .await
            .map_err(|err| map_sqlx_error(err, "insert initial business"))?;

            sqlx::query(
                "INSERT INTO users (id, business_id, full_name, email, password_hash, role, is_active, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(owner.id.as_uuid())
            .bind(owner.business_id.as_uuid())
            .bind(&owner.full_name)
            .bind(&owner.email)
            .bind(&owner.password_hash)
            .bind(owner.role.as_str())
            .bind(owner.is_active)
            .bind(owner.created_at)
            .bind(owner.updated_at)
            .execute(&mut *tx)
            .await
            .map_err(|err| map_sqlx_error(err, "insert initial owner"))?;

            sqlx::query(
                "INSERT INTO user_sessions (id, business_id, user_id, token_hash, user_agent, ip_address, expires_at, revoked_at, created_at, last_accessed_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(session.id.as_uuid())
            .bind(session.business_id.as_uuid())
            .bind(session.user_id.as_uuid())
            .bind(&session.token_hash)
            .bind(&session.user_agent)
            .bind(&session.ip_address)
            .bind(session.expires_at)
            .bind(session.revoked_at)
            .bind(session.created_at)
            .bind(session.last_accessed_at)
            .execute(&mut *tx)
            .await
            .map_err(|err| map_sqlx_error(err, "insert initial session"))?;

            insert_audit_tx(&mut tx, audit).await?;

            tx.commit()
                .await
                .map_err(|err| map_sqlx_error(err, "commit bootstrap transaction"))?;
            Ok(())
        })
    }
}

impl BusinessRepository for PostgresAuthRepository {
    fn find_by_id(
        &self,
        business_id: BusinessId,
    ) -> BoxFuture<'_, Result<Option<Business>, ApplicationError>> {
        let pool = self.pool.clone();
        Box::pin(async move {
            let row = sqlx::query(
                "SELECT id, name, phone, address, currency_code, timezone, receipt_footer, created_at, updated_at
                 FROM businesses
                 WHERE id = $1",
            )
            .bind(business_id.as_uuid())
            .fetch_optional(&pool)
            .await
            .map_err(|err| map_sqlx_error(err, "find business by id"))?;

            row.as_ref().map(parse_business_row).transpose()
        })
    }
}

impl UserRepository for PostgresAuthRepository {
    fn find_by_id(
        &self,
        business_id: BusinessId,
        user_id: UserId,
    ) -> BoxFuture<'_, Result<Option<User>, ApplicationError>> {
        let pool = self.pool.clone();
        Box::pin(async move {
            let row = sqlx::query(
                "SELECT id, business_id, full_name, email, password_hash, role, is_active, created_at, updated_at
                 FROM users
                 WHERE business_id = $1 AND id = $2",
            )
            .bind(business_id.as_uuid())
            .bind(user_id.as_uuid())
            .fetch_optional(&pool)
            .await
            .map_err(|err| map_sqlx_error(err, "find user by id"))?;

            row.as_ref().map(parse_user_row).transpose()
        })
    }

    fn find_by_email<'a>(
        &'a self,
        normalized_email: &'a str,
    ) -> BoxFuture<'a, Result<Option<User>, ApplicationError>> {
        let pool = self.pool.clone();
        Box::pin(async move {
            let row = sqlx::query(
                "SELECT id, business_id, full_name, email, password_hash, role, is_active, created_at, updated_at
                 FROM users
                 WHERE email = $1",
            )
            .bind(normalized_email)
            .fetch_optional(&pool)
            .await
            .map_err(|err| map_sqlx_error(err, "find user by email"))?;

            row.as_ref().map(parse_user_row).transpose()
        })
    }

    fn list_by_business(
        &self,
        business_id: BusinessId,
    ) -> BoxFuture<'_, Result<Vec<User>, ApplicationError>> {
        let pool = self.pool.clone();
        Box::pin(async move {
            let rows = sqlx::query(
                "SELECT id, business_id, full_name, email, password_hash, role, is_active, created_at, updated_at
                 FROM users
                 WHERE business_id = $1
                 ORDER BY created_at ASC",
            )
            .bind(business_id.as_uuid())
            .fetch_all(&pool)
            .await
            .map_err(|err| map_sqlx_error(err, "list users by business"))?;

            rows.iter().map(parse_user_row).collect()
        })
    }

    fn create_with_audit<'a>(
        &'a self,
        user: &'a User,
        audit: &'a AuditLog,
    ) -> BoxFuture<'a, Result<(), ApplicationError>> {
        let pool = self.pool.clone();
        Box::pin(async move {
            let mut tx = pool
                .begin()
                .await
                .map_err(|err| map_sqlx_error(err, "begin create user transaction"))?;

            sqlx::query(
                "INSERT INTO users (id, business_id, full_name, email, password_hash, role, is_active, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(user.id.as_uuid())
            .bind(user.business_id.as_uuid())
            .bind(&user.full_name)
            .bind(&user.email)
            .bind(&user.password_hash)
            .bind(user.role.as_str())
            .bind(user.is_active)
            .bind(user.created_at)
            .bind(user.updated_at)
            .execute(&mut *tx)
            .await
            .map_err(|err| map_sqlx_error(err, "create user"))?;

            insert_audit_tx(&mut tx, audit).await?;

            tx.commit()
                .await
                .map_err(|err| map_sqlx_error(err, "commit create user transaction"))?;
            Ok(())
        })
    }

    fn update_with_session_revocation<'a>(
        &'a self,
        user: &'a User,
        revoke_sessions: bool,
        revoked_at: DateTime<Utc>,
        audit: &'a AuditLog,
    ) -> BoxFuture<'a, Result<(), ApplicationError>> {
        let pool = self.pool.clone();
        Box::pin(async move {
            let mut tx = pool
                .begin()
                .await
                .map_err(|err| map_sqlx_error(err, "begin update user transaction"))?;

            let result = sqlx::query(
                "UPDATE users
                 SET full_name = $1, role = $2, is_active = $3, updated_at = $4
                 WHERE business_id = $5 AND id = $6",
            )
            .bind(&user.full_name)
            .bind(user.role.as_str())
            .bind(user.is_active)
            .bind(user.updated_at)
            .bind(user.business_id.as_uuid())
            .bind(user.id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(|err| map_sqlx_error(err, "update user"))?;

            if result.rows_affected() == 0 {
                return Err(ApplicationError::NotFound {
                    resource: "user",
                    identifier: user.id.to_string(),
                });
            }

            if revoke_sessions {
                sqlx::query(
                    "UPDATE user_sessions
                     SET revoked_at = $1
                     WHERE business_id = $2 AND user_id = $3 AND revoked_at IS NULL",
                )
                .bind(revoked_at)
                .bind(user.business_id.as_uuid())
                .bind(user.id.as_uuid())
                .execute(&mut *tx)
                .await
                .map_err(|err| map_sqlx_error(err, "revoke user sessions"))?;
            }

            insert_audit_tx(&mut tx, audit).await?;

            tx.commit()
                .await
                .map_err(|err| map_sqlx_error(err, "commit update user transaction"))?;
            Ok(())
        })
    }
}

impl SessionRepository for PostgresAuthRepository {
    fn create<'a>(
        &'a self,
        session: &'a AuthSession,
        audit: &'a AuditLog,
    ) -> BoxFuture<'a, Result<(), ApplicationError>> {
        let pool = self.pool.clone();
        Box::pin(async move {
            let mut tx = pool
                .begin()
                .await
                .map_err(|err| map_sqlx_error(err, "begin create session transaction"))?;

            sqlx::query(
                "INSERT INTO user_sessions (id, business_id, user_id, token_hash, user_agent, ip_address, expires_at, revoked_at, created_at, last_accessed_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(session.id.as_uuid())
            .bind(session.business_id.as_uuid())
            .bind(session.user_id.as_uuid())
            .bind(&session.token_hash)
            .bind(&session.user_agent)
            .bind(&session.ip_address)
            .bind(session.expires_at)
            .bind(session.revoked_at)
            .bind(session.created_at)
            .bind(session.last_accessed_at)
            .execute(&mut *tx)
            .await
            .map_err(|err| map_sqlx_error(err, "create session"))?;

            insert_audit_tx(&mut tx, audit).await?;

            tx.commit()
                .await
                .map_err(|err| map_sqlx_error(err, "commit create session transaction"))?;
            Ok(())
        })
    }

    fn find_by_token_hash<'a>(
        &'a self,
        token_hash: &'a str,
    ) -> BoxFuture<'a, Result<Option<AuthenticatedSessionRecord>, ApplicationError>> {
        let pool = self.pool.clone();
        Box::pin(async move {
            let row = sqlx::query(
                "SELECT
                    s.id AS s_id,
                    s.business_id AS s_business_id,
                    s.user_id AS s_user_id,
                    s.token_hash AS s_token_hash,
                    s.user_agent AS s_user_agent,
                    s.ip_address AS s_ip_address,
                    s.expires_at AS s_expires_at,
                    s.revoked_at AS s_revoked_at,
                    s.created_at AS s_created_at,
                    s.last_accessed_at AS s_last_accessed_at,
                    u.id AS u_id,
                    u.business_id AS u_business_id,
                    u.full_name AS u_full_name,
                    u.email AS u_email,
                    u.password_hash AS u_password_hash,
                    u.role AS u_role,
                    u.is_active AS u_is_active,
                    u.created_at AS u_created_at,
                    u.updated_at AS u_updated_at,
                    b.id AS b_id,
                    b.name AS b_name,
                    b.phone AS b_phone,
                    b.address AS b_address,
                    b.currency_code AS b_currency_code,
                    b.timezone AS b_timezone,
                    b.receipt_footer AS b_receipt_footer,
                    b.created_at AS b_created_at,
                    b.updated_at AS b_updated_at
                 FROM user_sessions s
                 INNER JOIN users u ON u.business_id = s.business_id AND u.id = s.user_id
                 INNER JOIN businesses b ON b.id = s.business_id
                 WHERE s.token_hash = $1",
            )
            .bind(token_hash)
            .fetch_optional(&pool)
            .await
            .map_err(|err| map_sqlx_error(err, "find session by token_hash"))?;

            let Some(row) = row else {
                return Ok(None);
            };

            let role_raw: String = row
                .try_get("u_role")
                .map_err(|err| map_sqlx_error(err, "read joined user role"))?;
            let currency_raw: String = row
                .try_get("b_currency_code")
                .map_err(|err| map_sqlx_error(err, "read joined business currency"))?;

            let session = AuthSession {
                id: SessionId::from_uuid(
                    row.try_get::<Uuid, _>("s_id")
                        .map_err(|err| map_sqlx_error(err, "read session id"))?,
                ),
                business_id: BusinessId::from_uuid(
                    row.try_get::<Uuid, _>("s_business_id")
                        .map_err(|err| map_sqlx_error(err, "read session business_id"))?,
                ),
                user_id: UserId::from_uuid(
                    row.try_get::<Uuid, _>("s_user_id")
                        .map_err(|err| map_sqlx_error(err, "read session user_id"))?,
                ),
                token_hash: row
                    .try_get("s_token_hash")
                    .map_err(|err| map_sqlx_error(err, "read session token_hash"))?,
                user_agent: row
                    .try_get("s_user_agent")
                    .map_err(|err| map_sqlx_error(err, "read session user_agent"))?,
                ip_address: row
                    .try_get("s_ip_address")
                    .map_err(|err| map_sqlx_error(err, "read session ip_address"))?,
                expires_at: row
                    .try_get("s_expires_at")
                    .map_err(|err| map_sqlx_error(err, "read session expires_at"))?,
                revoked_at: row
                    .try_get("s_revoked_at")
                    .map_err(|err| map_sqlx_error(err, "read session revoked_at"))?,
                created_at: row
                    .try_get("s_created_at")
                    .map_err(|err| map_sqlx_error(err, "read session created_at"))?,
                last_accessed_at: row
                    .try_get("s_last_accessed_at")
                    .map_err(|err| map_sqlx_error(err, "read session last_accessed_at"))?,
            };

            let user = User {
                id: UserId::from_uuid(
                    row.try_get::<Uuid, _>("u_id")
                        .map_err(|err| map_sqlx_error(err, "read joined user id"))?,
                ),
                business_id: BusinessId::from_uuid(
                    row.try_get::<Uuid, _>("u_business_id")
                        .map_err(|err| map_sqlx_error(err, "read joined user business_id"))?,
                ),
                full_name: row
                    .try_get("u_full_name")
                    .map_err(|err| map_sqlx_error(err, "read joined user full_name"))?,
                email: row
                    .try_get("u_email")
                    .map_err(|err| map_sqlx_error(err, "read joined user email"))?,
                password_hash: row
                    .try_get("u_password_hash")
                    .map_err(|err| map_sqlx_error(err, "read joined user password_hash"))?,
                role: UserRole::from_str(&role_raw)?,
                is_active: row
                    .try_get("u_is_active")
                    .map_err(|err| map_sqlx_error(err, "read joined user is_active"))?,
                created_at: row
                    .try_get("u_created_at")
                    .map_err(|err| map_sqlx_error(err, "read joined user created_at"))?,
                updated_at: row
                    .try_get("u_updated_at")
                    .map_err(|err| map_sqlx_error(err, "read joined user updated_at"))?,
            };

            let business = Business {
                id: BusinessId::from_uuid(
                    row.try_get::<Uuid, _>("b_id")
                        .map_err(|err| map_sqlx_error(err, "read joined business id"))?,
                ),
                name: row
                    .try_get("b_name")
                    .map_err(|err| map_sqlx_error(err, "read joined business name"))?,
                phone: row
                    .try_get("b_phone")
                    .map_err(|err| map_sqlx_error(err, "read joined business phone"))?,
                address: row
                    .try_get("b_address")
                    .map_err(|err| map_sqlx_error(err, "read joined business address"))?,
                currency: CurrencyCode::from_str(&currency_raw)?,
                timezone: row
                    .try_get("b_timezone")
                    .map_err(|err| map_sqlx_error(err, "read joined business timezone"))?,
                receipt_footer: row
                    .try_get("b_receipt_footer")
                    .map_err(|err| map_sqlx_error(err, "read joined business receipt_footer"))?,
                created_at: row
                    .try_get("b_created_at")
                    .map_err(|err| map_sqlx_error(err, "read joined business created_at"))?,
                updated_at: row
                    .try_get("b_updated_at")
                    .map_err(|err| map_sqlx_error(err, "read joined business updated_at"))?,
            };

            Ok(Some(AuthenticatedSessionRecord {
                session,
                user,
                business,
            }))
        })
    }

    fn revoke_session<'a>(
        &'a self,
        business_id: BusinessId,
        session_id: SessionId,
        revoked_at: DateTime<Utc>,
        audit: &'a AuditLog,
    ) -> BoxFuture<'a, Result<(), ApplicationError>> {
        let pool = self.pool.clone();
        Box::pin(async move {
            let mut tx = pool
                .begin()
                .await
                .map_err(|err| map_sqlx_error(err, "begin revoke session transaction"))?;

            sqlx::query(
                "UPDATE user_sessions
                 SET revoked_at = $1
                 WHERE business_id = $2 AND id = $3 AND revoked_at IS NULL",
            )
            .bind(revoked_at)
            .bind(business_id.as_uuid())
            .bind(session_id.as_uuid())
            .execute(&mut *tx)
            .await
            .map_err(|err| map_sqlx_error(err, "revoke session"))?;

            insert_audit_tx(&mut tx, audit).await?;

            tx.commit()
                .await
                .map_err(|err| map_sqlx_error(err, "commit revoke session transaction"))?;
            Ok(())
        })
    }
}

impl AuditLogRepository for PostgresAuthRepository {
    fn record<'a>(&'a self, entry: &'a AuditLog) -> BoxFuture<'a, Result<(), ApplicationError>> {
        let pool = self.pool.clone();
        Box::pin(async move {
            let mut tx = pool
                .begin()
                .await
                .map_err(|err| map_sqlx_error(err, "begin audit log transaction"))?;
            insert_audit_tx(&mut tx, entry).await?;
            tx.commit()
                .await
                .map_err(|err| map_sqlx_error(err, "commit audit log transaction"))?;
            Ok(())
        })
    }
}
