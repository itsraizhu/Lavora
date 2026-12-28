use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::entities::{User, UserRole};
use crate::error::DomainError;
use crate::ids::{BusinessId, SessionId, UserId};

pub const MIN_PASSWORD_LEN: usize = 8;
pub const MAX_PASSWORD_LEN: usize = 128;
pub const MAX_NAME_LEN: usize = 120;
pub const MAX_EMAIL_LEN: usize = 254;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    ManageUsers,
    ManageBusinessSettings,
    ManageServices,
    ViewReports,
    ViewServices,
    ManageCustomers,
    ManageOrders,
    UpdateOrderStatus,
    RecordPayments,
}

impl Permission {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ManageUsers => "manage_users",
            Self::ManageBusinessSettings => "manage_business_settings",
            Self::ManageServices => "manage_services",
            Self::ViewReports => "view_reports",
            Self::ViewServices => "view_services",
            Self::ManageCustomers => "manage_customers",
            Self::ManageOrders => "manage_orders",
            Self::UpdateOrderStatus => "update_order_status",
            Self::RecordPayments => "record_payments",
        }
    }
}

impl UserRole {
    #[must_use]
    pub const fn has_permission(self, permission: Permission) -> bool {
        match self {
            Self::Owner => true,
            Self::Staff => matches!(
                permission,
                Permission::ViewServices
                    | Permission::ManageCustomers
                    | Permission::ManageOrders
                    | Permission::UpdateOrderStatus
                    | Permission::RecordPayments
            ),
        }
    }
}

pub fn authorize_role(role: UserRole, permission: Permission) -> Result<(), DomainError> {
    if role.has_permission(permission) {
        Ok(())
    } else {
        Err(DomainError::InsufficientPermissions {
            role,
            permission: permission.as_str(),
        })
    }
}

pub fn normalize_and_validate_email(raw: &str) -> Result<String, DomainError> {
    let normalized = raw.trim().to_ascii_lowercase();
    if normalized.is_empty() || normalized.len() > MAX_EMAIL_LEN {
        return Err(DomainError::Validation {
            field: "email",
            reason: "must be between 1 and 254 characters".to_owned(),
        });
    }
    if normalized.chars().any(char::is_whitespace) {
        return Err(DomainError::Validation {
            field: "email",
            reason: "must not contain whitespace".to_owned(),
        });
    }

    let mut parts = normalized.split('@');
    let local = parts.next().unwrap_or_default();
    let domain = parts.next().unwrap_or_default();
    if parts.next().is_some()
        || local.is_empty()
        || domain.is_empty()
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
    {
        return Err(DomainError::Validation {
            field: "email",
            reason: "must be a valid email address".to_owned(),
        });
    }

    Ok(normalized)
}

pub fn validate_password_strength(raw: &str) -> Result<(), DomainError> {
    let char_count = raw.chars().count();
    if !(MIN_PASSWORD_LEN..=MAX_PASSWORD_LEN).contains(&char_count) {
        return Err(DomainError::Validation {
            field: "password",
            reason: format!("must be between {MIN_PASSWORD_LEN} and {MAX_PASSWORD_LEN} characters"),
        });
    }
    if raw.trim().is_empty() {
        return Err(DomainError::Validation {
            field: "password",
            reason: "must not be blank".to_owned(),
        });
    }
    Ok(())
}

pub fn validate_person_name(field: &'static str, raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    let char_count = trimmed.chars().count();
    if char_count == 0 || char_count > MAX_NAME_LEN {
        return Err(DomainError::Validation {
            field,
            reason: format!("must be between 1 and {MAX_NAME_LEN} characters"),
        });
    }
    Ok(trimmed.to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthSession {
    pub id: SessionId,
    pub business_id: BusinessId,
    pub user_id: UserId,
    #[serde(skip_serializing)]
    pub token_hash: String,
    pub user_agent: Option<String>,
    pub ip_address: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub last_accessed_at: DateTime<Utc>,
}

impl AuthSession {
    #[must_use]
    pub fn is_active_at(&self, now: DateTime<Utc>) -> bool {
        self.revoked_at.is_none() && self.expires_at > now
    }
}

impl User {
    /// Applies an owner-initiated update to a user within the same business.
    /// Returns `Ok(true)` if existing sessions for this user must be revoked immediately.
    pub fn apply_owner_update(
        &mut self,
        actor_user_id: UserId,
        full_name: Option<&str>,
        role: Option<UserRole>,
        is_active: Option<bool>,
        now: DateTime<Utc>,
    ) -> Result<bool, DomainError> {
        let mut revoke_sessions = false;

        if let Some(new_name) = full_name {
            self.full_name = validate_person_name("full_name", new_name)?;
        }

        if let Some(new_role) = role {
            if self.id == actor_user_id && new_role != UserRole::Owner {
                return Err(DomainError::CannotDemoteSelf);
            }
            if new_role != self.role {
                self.role = new_role;
                revoke_sessions = true;
            }
        }

        if let Some(new_active) = is_active {
            if self.id == actor_user_id && !new_active {
                return Err(DomainError::CannotDeactivateSelf);
            }
            if !new_active && self.is_active {
                revoke_sessions = true;
            }
            self.is_active = new_active;
        }

        self.updated_at = now;
        Ok(revoke_sessions)
    }
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, Utc};

    use crate::entities::{User, UserRole};
    use crate::error::DomainError;
    use crate::ids::{BusinessId, SessionId, UserId};

    use super::{
        AuthSession, Permission, authorize_role, normalize_and_validate_email,
        validate_password_strength,
    };

    #[test]
    fn validates_emails_passwords_and_rbac_matrix() -> Result<(), DomainError> {
        assert_eq!(
            normalize_and_validate_email("  Owner@Lavora.ID ")?,
            "owner@lavora.id"
        );
        assert!(normalize_and_validate_email("not-an-email").is_err());
        assert!(normalize_and_validate_email("user@localhost").is_err());

        validate_password_strength("SecurePass123")?;
        assert!(validate_password_strength("short").is_err());
        assert!(validate_password_strength("        ").is_err());

        assert!(UserRole::Owner.has_permission(Permission::ManageUsers));
        assert!(UserRole::Owner.has_permission(Permission::ViewReports));
        assert!(!UserRole::Staff.has_permission(Permission::ManageUsers));
        assert!(!UserRole::Staff.has_permission(Permission::ViewReports));
        assert!(UserRole::Staff.has_permission(Permission::ManageOrders));
        assert_eq!(
            authorize_role(UserRole::Staff, Permission::ManageUsers),
            Err(DomainError::InsufficientPermissions {
                role: UserRole::Staff,
                permission: "manage_users",
            })
        );
        Ok(())
    }

    #[test]
    fn enforces_session_activity_and_prevents_owner_self_lockout() -> Result<(), DomainError> {
        let now = Utc::now();
        let owner_id = UserId::new();
        let business_id = BusinessId::new();

        let active_session = AuthSession {
            id: SessionId::new(),
            business_id,
            user_id: owner_id,
            token_hash: "a".repeat(64),
            user_agent: None,
            ip_address: None,
            expires_at: now + Duration::hours(1),
            revoked_at: None,
            created_at: now,
            last_accessed_at: now,
        };
        assert!(active_session.is_active_at(now));
        assert!(!active_session.is_active_at(now + Duration::hours(2)));

        let mut owner = User {
            id: owner_id,
            business_id,
            full_name: "Pemilik".to_owned(),
            email: "owner@lavora.id".to_owned(),
            password_hash: "$argon2id$v=19$placeholder".to_owned(),
            role: UserRole::Owner,
            is_active: true,
            created_at: now,
            updated_at: now,
        };

        assert_eq!(
            owner.apply_owner_update(owner_id, None, None, Some(false), now),
            Err(DomainError::CannotDeactivateSelf)
        );
        assert_eq!(
            owner.apply_owner_update(owner_id, None, Some(UserRole::Staff), None, now),
            Err(DomainError::CannotDemoteSelf)
        );

        let other_owner = UserId::new();
        let should_revoke = owner.apply_owner_update(other_owner, None, None, Some(false), now)?;
        assert!(should_revoke);
        assert!(!owner.is_active);
        Ok(())
    }
}
