use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use serde_json::json;

use lavora_domain::{
    AuditLog, AuditLogId, AuthSession, Business, BusinessId, SessionId, User, UserId, UserRole,
    normalize_and_validate_email, validate_password_strength, validate_person_name,
};

use crate::context::ActorContext;
use crate::error::ApplicationError;
use crate::ports::{
    AuthBootstrapRepository, BusinessRepository, PasswordHasherPort, SessionRepository,
    SessionTokenPort, UserRepository,
};

const DEFAULT_TIMEZONE: &str = "Asia/Jakarta";
const INVALID_CREDENTIALS_MSG: &str = "Invalid email or password.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BootstrapStatus {
    pub initialized: bool,
}

#[derive(Debug, Clone)]
pub struct BootstrapOwnerCommand {
    pub business_name: String,
    pub timezone: Option<String>,
    pub owner_full_name: String,
    pub owner_email: String,
    pub owner_password: String,
    pub user_agent: Option<String>,
    pub ip_address: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LoginCommand {
    pub email: String,
    pub password: String,
    pub user_agent: Option<String>,
    pub ip_address: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AuthSessionOutput {
    pub raw_session_token: String,
    pub csrf_token: String,
    pub expires_at: DateTime<Utc>,
    pub user: User,
    pub business: Business,
}

#[derive(Debug, Clone)]
pub struct AuthenticatedPrincipal {
    pub actor: ActorContext,
    pub session_id: SessionId,
    pub expires_at: DateTime<Utc>,
    pub csrf_token: String,
    pub user: User,
    pub business: Business,
}

pub struct AuthUseCases {
    bootstrap_repo: Arc<dyn AuthBootstrapRepository>,
    user_repo: Arc<dyn UserRepository>,
    business_repo: Arc<dyn BusinessRepository>,
    session_repo: Arc<dyn SessionRepository>,
    password_hasher: Arc<dyn PasswordHasherPort>,
    session_tokens: Arc<dyn SessionTokenPort>,
    session_ttl: Duration,
}

impl AuthUseCases {
    #[must_use]
    pub fn new(
        bootstrap_repo: Arc<dyn AuthBootstrapRepository>,
        user_repo: Arc<dyn UserRepository>,
        business_repo: Arc<dyn BusinessRepository>,
        session_repo: Arc<dyn SessionRepository>,
        password_hasher: Arc<dyn PasswordHasherPort>,
        session_tokens: Arc<dyn SessionTokenPort>,
        session_ttl: Duration,
    ) -> Self {
        Self {
            bootstrap_repo,
            user_repo,
            business_repo,
            session_repo,
            password_hasher,
            session_tokens,
            session_ttl,
        }
    }

    pub async fn bootstrap_status(&self) -> Result<BootstrapStatus, ApplicationError> {
        let initialized = self.bootstrap_repo.is_initialized().await?;
        Ok(BootstrapStatus { initialized })
    }

    pub async fn bootstrap_owner(
        &self,
        cmd: BootstrapOwnerCommand,
    ) -> Result<AuthSessionOutput, ApplicationError> {
        let now = Utc::now();
        let timezone = cmd
            .timezone
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or(DEFAULT_TIMEZONE);
        let business = Business::new(BusinessId::new(), &cmd.business_name, timezone, now)?;
        let owner_full_name = validate_person_name("owner_full_name", &cmd.owner_full_name)?;
        let owner_email = normalize_and_validate_email(&cmd.owner_email)?;
        validate_password_strength(&cmd.owner_password)?;

        let password_hash = self
            .password_hasher
            .hash_password(&cmd.owner_password)
            .await?;

        let owner = User {
            id: UserId::new(),
            business_id: business.id,
            full_name: owner_full_name,
            email: owner_email,
            password_hash,
            role: UserRole::Owner,
            is_active: true,
            created_at: now,
            updated_at: now,
        };

        let generated = self.session_tokens.generate_token()?;
        let expires_at = now + self.session_ttl;
        let session = AuthSession {
            id: SessionId::new(),
            business_id: business.id,
            user_id: owner.id,
            token_hash: generated.token_hash.clone(),
            user_agent: cmd.user_agent,
            ip_address: cmd.ip_address,
            expires_at,
            revoked_at: None,
            created_at: now,
            last_accessed_at: now,
        };
        let audit = AuditLog {
            id: AuditLogId::new(),
            business_id: business.id,
            actor_user_id: Some(owner.id),
            entity_type: "user".to_owned(),
            entity_id: owner.id.to_string(),
            action: "auth.owner_bootstrapped".to_owned(),
            metadata: json!({ "business_id": business.id.to_string(), "role": "owner" }),
            created_at: now,
        };

        self.bootstrap_repo
            .bootstrap_initial_owner(&business, &owner, &session, &audit)
            .await?;

        let csrf_token = self
            .session_tokens
            .derive_csrf_token(session.id, &session.token_hash);

        Ok(AuthSessionOutput {
            raw_session_token: generated.raw_token,
            csrf_token,
            expires_at,
            user: owner,
            business,
        })
    }

    pub async fn login(&self, cmd: LoginCommand) -> Result<AuthSessionOutput, ApplicationError> {
        let Ok(normalized_email) = normalize_and_validate_email(&cmd.email) else {
            let _ = self.password_hasher.verify_dummy(&cmd.password).await;
            return Err(ApplicationError::Unauthorized(
                INVALID_CREDENTIALS_MSG.to_owned(),
            ));
        };

        if cmd.password.is_empty() {
            let _ = self.password_hasher.verify_dummy("").await;
            return Err(ApplicationError::Unauthorized(
                INVALID_CREDENTIALS_MSG.to_owned(),
            ));
        }

        let Some(user) = self.user_repo.find_by_email(&normalized_email).await? else {
            let _ = self.password_hasher.verify_dummy(&cmd.password).await;
            return Err(ApplicationError::Unauthorized(
                INVALID_CREDENTIALS_MSG.to_owned(),
            ));
        };

        let valid_password = self
            .password_hasher
            .verify_password(&cmd.password, &user.password_hash)
            .await?;
        if !valid_password {
            return Err(ApplicationError::Unauthorized(
                INVALID_CREDENTIALS_MSG.to_owned(),
            ));
        }

        if !user.is_active {
            return Err(ApplicationError::AccountDeactivated(
                "Account has been deactivated. Contact the business owner.".to_owned(),
            ));
        }

        let business = self
            .business_repo
            .find_by_id(user.business_id)
            .await?
            .ok_or_else(|| {
                ApplicationError::Internal("user references missing business record".to_owned())
            })?;

        let now = Utc::now();
        let generated = self.session_tokens.generate_token()?;
        let expires_at = now + self.session_ttl;
        let session = AuthSession {
            id: SessionId::new(),
            business_id: user.business_id,
            user_id: user.id,
            token_hash: generated.token_hash.clone(),
            user_agent: cmd.user_agent,
            ip_address: cmd.ip_address,
            expires_at,
            revoked_at: None,
            created_at: now,
            last_accessed_at: now,
        };
        let audit = AuditLog {
            id: AuditLogId::new(),
            business_id: user.business_id,
            actor_user_id: Some(user.id),
            entity_type: "session".to_owned(),
            entity_id: session.id.to_string(),
            action: "auth.login_succeeded".to_owned(),
            metadata: json!({ "role": user.role.as_str() }),
            created_at: now,
        };

        self.session_repo.create(&session, &audit).await?;

        let csrf_token = self
            .session_tokens
            .derive_csrf_token(session.id, &session.token_hash);

        Ok(AuthSessionOutput {
            raw_session_token: generated.raw_token,
            csrf_token,
            expires_at,
            user,
            business,
        })
    }

    pub async fn authenticate_request(
        &self,
        raw_token: &str,
        require_csrf: bool,
        provided_csrf: Option<&str>,
    ) -> Result<AuthenticatedPrincipal, ApplicationError> {
        let trimmed_token = raw_token.trim();
        if trimmed_token.is_empty() {
            return Err(ApplicationError::Unauthorized(
                "Missing authentication token.".to_owned(),
            ));
        }

        let token_hash = self.session_tokens.hash_token(trimmed_token);
        let Some(record) = self.session_repo.find_by_token_hash(&token_hash).await? else {
            return Err(ApplicationError::Unauthorized(
                "Invalid or expired session.".to_owned(),
            ));
        };

        let now = Utc::now();
        if !record.session.is_active_at(now) {
            return Err(ApplicationError::Unauthorized(
                "Invalid or expired session.".to_owned(),
            ));
        }

        if !record.user.is_active {
            return Err(ApplicationError::AccountDeactivated(
                "Account has been deactivated.".to_owned(),
            ));
        }

        if require_csrf {
            let valid_csrf = provided_csrf.is_some_and(|candidate| {
                self.session_tokens.verify_csrf_token(
                    record.session.id,
                    &record.session.token_hash,
                    candidate.trim(),
                )
            });
            if !valid_csrf {
                return Err(ApplicationError::CsrfValidationFailed(
                    "Missing or invalid X-CSRF-Token header.".to_owned(),
                ));
            }
        }

        let csrf_token = self
            .session_tokens
            .derive_csrf_token(record.session.id, &record.session.token_hash);

        Ok(AuthenticatedPrincipal {
            actor: ActorContext {
                business_id: record.user.business_id,
                user_id: record.user.id,
                role: record.user.role,
            },
            session_id: record.session.id,
            expires_at: record.session.expires_at,
            csrf_token,
            user: record.user,
            business: record.business,
        })
    }

    pub async fn logout(
        &self,
        actor: &ActorContext,
        session_id: SessionId,
    ) -> Result<(), ApplicationError> {
        let now = Utc::now();
        let audit = AuditLog {
            id: AuditLogId::new(),
            business_id: actor.business_id,
            actor_user_id: Some(actor.user_id),
            entity_type: "session".to_owned(),
            entity_id: session_id.to_string(),
            action: "auth.logout".to_owned(),
            metadata: json!({}),
            created_at: now,
        };
        self.session_repo
            .revoke_session(actor.business_id, session_id, now, &audit)
            .await
    }
}
