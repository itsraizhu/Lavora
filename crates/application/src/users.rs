use std::sync::Arc;

use chrono::Utc;
use serde_json::json;

use lavora_domain::{
    AuditLog, AuditLogId, Permission, User, UserId, UserRole, authorize_role,
    normalize_and_validate_email, validate_password_strength, validate_person_name,
};

use crate::context::ActorContext;
use crate::error::ApplicationError;
use crate::ports::{PasswordHasherPort, UserRepository};

#[derive(Debug, Clone)]
pub struct CreateUserCommand {
    pub full_name: String,
    pub email: String,
    pub password: String,
    pub role: UserRole,
}

#[derive(Debug, Clone)]
pub struct UpdateUserCommand {
    pub full_name: Option<String>,
    pub role: Option<UserRole>,
    pub is_active: Option<bool>,
}

pub struct UserManagementUseCases {
    user_repo: Arc<dyn UserRepository>,
    password_hasher: Arc<dyn PasswordHasherPort>,
}

impl UserManagementUseCases {
    #[must_use]
    pub fn new(
        user_repo: Arc<dyn UserRepository>,
        password_hasher: Arc<dyn PasswordHasherPort>,
    ) -> Self {
        Self {
            user_repo,
            password_hasher,
        }
    }

    pub async fn list_users(&self, actor: &ActorContext) -> Result<Vec<User>, ApplicationError> {
        require_permission(actor, Permission::ManageUsers)?;
        self.user_repo.list_by_business(actor.business_id).await
    }

    pub async fn create_user(
        &self,
        actor: &ActorContext,
        cmd: CreateUserCommand,
    ) -> Result<User, ApplicationError> {
        require_permission(actor, Permission::ManageUsers)?;

        let full_name = validate_person_name("full_name", &cmd.full_name)?;
        let email = normalize_and_validate_email(&cmd.email)?;
        validate_password_strength(&cmd.password)?;

        let password_hash = self.password_hasher.hash_password(&cmd.password).await?;
        let now = Utc::now();

        let user = User {
            id: UserId::new(),
            business_id: actor.business_id,
            full_name,
            email,
            password_hash,
            role: cmd.role,
            is_active: true,
            created_at: now,
            updated_at: now,
        };
        let audit = AuditLog {
            id: AuditLogId::new(),
            business_id: actor.business_id,
            actor_user_id: Some(actor.user_id),
            entity_type: "user".to_owned(),
            entity_id: user.id.to_string(),
            action: "user.created".to_owned(),
            metadata: json!({ "role": user.role.as_str(), "is_active": user.is_active }),
            created_at: now,
        };

        self.user_repo.create_with_audit(&user, &audit).await?;
        Ok(user)
    }

    pub async fn update_user(
        &self,
        actor: &ActorContext,
        target_user_id: UserId,
        cmd: UpdateUserCommand,
    ) -> Result<User, ApplicationError> {
        require_permission(actor, Permission::ManageUsers)?;

        if cmd.full_name.is_none() && cmd.role.is_none() && cmd.is_active.is_none() {
            return Err(ApplicationError::Validation(
                "at least one field (full_name, role, or is_active) must be provided".to_owned(),
            ));
        }

        let mut user = self
            .user_repo
            .find_by_id(actor.business_id, target_user_id)
            .await?
            .ok_or_else(|| ApplicationError::NotFound {
                resource: "user",
                identifier: target_user_id.to_string(),
            })?;

        let now = Utc::now();
        let revoke_sessions = user.apply_owner_update(
            actor.user_id,
            cmd.full_name.as_deref(),
            cmd.role,
            cmd.is_active,
            now,
        )?;

        let action = match cmd.is_active {
            Some(false) => "user.deactivated",
            Some(true) => "user.activated",
            None => "user.updated",
        };
        let audit = AuditLog {
            id: AuditLogId::new(),
            business_id: actor.business_id,
            actor_user_id: Some(actor.user_id),
            entity_type: "user".to_owned(),
            entity_id: user.id.to_string(),
            action: action.to_owned(),
            metadata: json!({
                "role": user.role.as_str(),
                "is_active": user.is_active,
                "sessions_revoked": revoke_sessions,
            }),
            created_at: now,
        };

        self.user_repo
            .update_with_session_revocation(&user, revoke_sessions, now, &audit)
            .await?;

        Ok(user)
    }
}

pub fn require_permission(
    actor: &ActorContext,
    permission: Permission,
) -> Result<(), ApplicationError> {
    authorize_role(actor.role, permission)
        .map_err(|err| ApplicationError::Forbidden(err.to_string()))
}
