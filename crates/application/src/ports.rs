use std::future::Future;
use std::pin::Pin;

use chrono::{DateTime, Utc};
use serde::Serialize;

use lavora_domain::{
    AuditLog, AuthSession, Business, BusinessId, Customer, CustomerId, LaundryService, Order,
    OrderId, Payment, ServiceId, SessionId, User, UserId,
};

use crate::error::ApplicationError;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DatabaseReadiness {
    pub connected: bool,
    pub applied_migrations: i64,
}

#[derive(Debug, Clone)]
pub struct GeneratedSessionToken {
    pub raw_token: String,
    pub token_hash: String,
}

#[derive(Debug, Clone)]
pub struct AuthenticatedSessionRecord {
    pub session: AuthSession,
    pub user: User,
    pub business: Business,
}

pub trait DatabaseHealthPort: Send + Sync {
    fn check_readiness(&self) -> BoxFuture<'_, Result<DatabaseReadiness, ApplicationError>>;
}

pub trait PasswordHasherPort: Send + Sync {
    fn hash_password<'a>(
        &'a self,
        plain_password: &'a str,
    ) -> BoxFuture<'a, Result<String, ApplicationError>>;

    fn verify_password<'a>(
        &'a self,
        plain_password: &'a str,
        password_hash: &'a str,
    ) -> BoxFuture<'a, Result<bool, ApplicationError>>;

    fn verify_dummy<'a>(
        &'a self,
        plain_password: &'a str,
    ) -> BoxFuture<'a, Result<(), ApplicationError>>;
}

pub trait SessionTokenPort: Send + Sync {
    fn generate_token(&self) -> Result<GeneratedSessionToken, ApplicationError>;
    fn hash_token(&self, raw_token: &str) -> String;
    fn derive_csrf_token(&self, session_id: SessionId, token_hash: &str) -> String;
    fn verify_csrf_token(&self, session_id: SessionId, token_hash: &str, candidate: &str) -> bool;
}

pub trait AuthBootstrapRepository: Send + Sync {
    fn is_initialized(&self) -> BoxFuture<'_, Result<bool, ApplicationError>>;

    fn bootstrap_initial_owner<'a>(
        &'a self,
        business: &'a Business,
        owner: &'a User,
        session: &'a AuthSession,
        audit: &'a AuditLog,
    ) -> BoxFuture<'a, Result<(), ApplicationError>>;
}

pub trait SessionRepository: Send + Sync {
    fn create<'a>(
        &'a self,
        session: &'a AuthSession,
        audit: &'a AuditLog,
    ) -> BoxFuture<'a, Result<(), ApplicationError>>;

    fn find_by_token_hash<'a>(
        &'a self,
        token_hash: &'a str,
    ) -> BoxFuture<'a, Result<Option<AuthenticatedSessionRecord>, ApplicationError>>;

    fn revoke_session<'a>(
        &'a self,
        business_id: BusinessId,
        session_id: SessionId,
        revoked_at: DateTime<Utc>,
        audit: &'a AuditLog,
    ) -> BoxFuture<'a, Result<(), ApplicationError>>;
}

pub trait BusinessRepository: Send + Sync {
    fn find_by_id(
        &self,
        business_id: BusinessId,
    ) -> BoxFuture<'_, Result<Option<Business>, ApplicationError>>;
}

pub trait UserRepository: Send + Sync {
    fn find_by_id(
        &self,
        business_id: BusinessId,
        user_id: UserId,
    ) -> BoxFuture<'_, Result<Option<User>, ApplicationError>>;

    fn find_by_email<'a>(
        &'a self,
        normalized_email: &'a str,
    ) -> BoxFuture<'a, Result<Option<User>, ApplicationError>>;

    fn list_by_business(
        &self,
        business_id: BusinessId,
    ) -> BoxFuture<'_, Result<Vec<User>, ApplicationError>>;

    fn create_with_audit<'a>(
        &'a self,
        user: &'a User,
        audit: &'a AuditLog,
    ) -> BoxFuture<'a, Result<(), ApplicationError>>;

    fn update_with_session_revocation<'a>(
        &'a self,
        user: &'a User,
        revoke_sessions: bool,
        revoked_at: DateTime<Utc>,
        audit: &'a AuditLog,
    ) -> BoxFuture<'a, Result<(), ApplicationError>>;
}

pub trait CustomerRepository: Send + Sync {
    fn find_by_id(
        &self,
        business_id: BusinessId,
        customer_id: CustomerId,
    ) -> BoxFuture<'_, Result<Option<Customer>, ApplicationError>>;
}

pub trait ServiceRepository: Send + Sync {
    fn find_by_id(
        &self,
        business_id: BusinessId,
        service_id: ServiceId,
    ) -> BoxFuture<'_, Result<Option<LaundryService>, ApplicationError>>;
}

pub trait OrderRepository: Send + Sync {
    fn find_by_id(
        &self,
        business_id: BusinessId,
        order_id: OrderId,
    ) -> BoxFuture<'_, Result<Option<Order>, ApplicationError>>;
}

pub trait PaymentRepository: Send + Sync {
    fn list_by_order(
        &self,
        business_id: BusinessId,
        order_id: OrderId,
    ) -> BoxFuture<'_, Result<Vec<Payment>, ApplicationError>>;
}

pub trait AuditLogRepository: Send + Sync {
    fn record<'a>(&'a self, entry: &'a AuditLog) -> BoxFuture<'a, Result<(), ApplicationError>>;
}
