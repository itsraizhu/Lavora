//! Application use cases, actor/tenant context, and repository ports.
//! This crate depends on `lavora-domain` and `lavora-shared`, never on Axum or SQLx.

pub mod auth;
pub mod context;
pub mod error;
pub mod health;
pub mod ports;
pub mod users;

pub use auth::{
    AuthSessionOutput, AuthUseCases, AuthenticatedPrincipal, BootstrapOwnerCommand,
    BootstrapStatus, LoginCommand,
};
pub use context::ActorContext;
pub use error::ApplicationError;
pub use health::{CheckSystemHealthUseCase, SystemHealthReport};
pub use ports::{
    AuditLogRepository, AuthBootstrapRepository, AuthenticatedSessionRecord, BoxFuture,
    BusinessRepository, CustomerRepository, DatabaseHealthPort, DatabaseReadiness,
    GeneratedSessionToken, OrderRepository, PasswordHasherPort, PaymentRepository,
    ServiceRepository, SessionRepository, SessionTokenPort, UserRepository,
};
pub use users::{CreateUserCommand, UpdateUserCommand, UserManagementUseCases, require_permission};

pub const LAYER_NAME: &str = "application";

#[must_use]
pub fn linked_layers() -> [&'static str; 2] {
    [LAYER_NAME, lavora_domain::LAYER_NAME]
}

#[must_use]
pub fn api_base_path() -> &'static str {
    lavora_shared::API_V1_BASE_PATH
}

#[cfg(test)]
mod tests {
    use super::{api_base_path, linked_layers};

    #[test]
    fn application_links_domain_and_shared_layers() {
        assert_eq!(linked_layers(), ["application", "domain"]);
        assert_eq!(api_base_path(), "/api/v1");
    }
}
