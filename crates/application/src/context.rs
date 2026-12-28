use lavora_domain::{BusinessId, UserId, UserRole};

/// Explicit authenticated actor and business tenant context passed to
/// application use cases so cross-business data scoping is enforced consistently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorContext {
    pub business_id: BusinessId,
    pub user_id: UserId,
    pub role: UserRole,
}
