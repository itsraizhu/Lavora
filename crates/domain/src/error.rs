use thiserror::Error;

use crate::entities::{OrderStatus, UserRole};
use crate::money::{CurrencyCode, PricingUnit};

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    #[error("validation failed for '{field}': {reason}")]
    Validation { field: &'static str, reason: String },

    #[error("monetary amount cannot be negative: {0}")]
    NegativeAmount(i64),

    #[error("payment amount must be greater than zero: {0}")]
    NonPositivePaymentAmount(i64),

    #[error("currency mismatch: expected {expected}, got {actual}")]
    CurrencyMismatch {
        expected: CurrencyCode,
        actual: CurrencyCode,
    },

    #[error("monetary calculation overflowed supported integer bounds")]
    MonetaryOverflow,

    #[error("quantity must be greater than zero (milli-units: {0})")]
    InvalidQuantity(i64),

    #[error("unit '{unit}' requires whole-number quantities (got {milli_units} milli-units)")]
    FractionalUnitNotAllowed { unit: PricingUnit, milli_units: i64 },

    #[error("an order must contain at least one service line item")]
    EmptyOrderItems,

    #[error("discount ({discount_minor}) cannot exceed gross amount ({gross_minor})")]
    DiscountExceedsGrossAmount {
        gross_minor: i64,
        discount_minor: i64,
    },

    #[error(
        "overpayment is not allowed: outstanding balance is {outstanding_minor}, attempted payment is {attempted_minor}"
    )]
    OverpaymentNotAllowed {
        outstanding_minor: i64,
        attempted_minor: i64,
    },

    #[error("invalid order status transition from '{from}' to '{to}'")]
    InvalidStatusTransition { from: OrderStatus, to: OrderStatus },

    #[error("cross-business data access is not permitted")]
    CrossBusinessAccessDenied,

    #[error("role '{role}' does not have required permission '{permission}'")]
    InsufficientPermissions {
        role: UserRole,
        permission: &'static str,
    },

    #[error("user account is deactivated")]
    AccountDeactivated,

    #[error("an owner cannot deactivate their own account")]
    CannotDeactivateSelf,

    #[error("an owner cannot demote their own role")]
    CannotDemoteSelf,
}
