use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::DomainError;
use crate::ids::{
    AuditLogId, BusinessId, CustomerId, OrderId, OrderItemId, OrderStatusHistoryId, PaymentId,
    ServiceId, UserId,
};
use crate::money::{CurrencyCode, Money, PricingUnit, Quantity, calculate_line_subtotal};

fn validate_non_empty(field: &'static str, raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Validation {
            field,
            reason: "must not be empty".to_owned(),
        });
    }
    Ok(trimmed.to_owned())
}

pub fn ensure_same_business(expected: BusinessId, actual: BusinessId) -> Result<(), DomainError> {
    if expected != actual {
        return Err(DomainError::CrossBusinessAccessDenied);
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Business {
    pub id: BusinessId,
    pub name: String,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub currency: CurrencyCode,
    pub timezone: String,
    pub receipt_footer: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Business {
    pub fn new(
        id: BusinessId,
        name: &str,
        timezone: &str,
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id,
            name: validate_non_empty("name", name)?,
            phone: None,
            address: None,
            currency: CurrencyCode::Idr,
            timezone: validate_non_empty("timezone", timezone)?,
            receipt_footer: None,
            created_at: now,
            updated_at: now,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserRole {
    Owner,
    Staff,
}

impl UserRole {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Staff => "staff",
        }
    }

    #[must_use]
    pub const fn can_manage_staff(self) -> bool {
        matches!(self, Self::Owner)
    }

    #[must_use]
    pub const fn can_manage_services(self) -> bool {
        matches!(self, Self::Owner)
    }

    #[must_use]
    pub const fn can_manage_settings(self) -> bool {
        matches!(self, Self::Owner)
    }

    #[must_use]
    pub const fn can_view_reports(self) -> bool {
        matches!(self, Self::Owner)
    }
}

impl fmt::Display for UserRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for UserRole {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "owner" => Ok(Self::Owner),
            "staff" => Ok(Self::Staff),
            other => Err(DomainError::Validation {
                field: "role",
                reason: format!("unsupported user role '{other}'"),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub id: UserId,
    pub business_id: BusinessId,
    pub full_name: String,
    pub email: String,
    #[serde(skip_serializing)]
    pub password_hash: String,
    pub role: UserRole,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Customer {
    pub id: CustomerId,
    pub business_id: BusinessId,
    pub name: String,
    pub phone: String,
    pub address: Option<String>,
    pub notes: Option<String>,
    pub archived_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Customer {
    #[must_use]
    pub const fn is_archived(&self) -> bool {
        self.archived_at.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaundryService {
    pub id: ServiceId,
    pub business_id: BusinessId,
    pub name: String,
    pub description: Option<String>,
    pub pricing_unit: PricingUnit,
    pub unit_price: Money,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrderStatus {
    Received,
    Washing,
    Drying,
    Ironing,
    ReadyForPickup,
    Completed,
    Cancelled,
}

impl OrderStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Received => "received",
            Self::Washing => "washing",
            Self::Drying => "drying",
            Self::Ironing => "ironing",
            Self::ReadyForPickup => "ready_for_pickup",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }

    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled)
    }

    /// Forward operational progression (allowing skipped optional stages such as
    /// ironing-only orders) and cancellation prior to completion.
    /// Terminal statuses (`Completed`, `Cancelled`) cannot transition in the standard flow.
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        match self {
            Self::Received => matches!(
                next,
                Self::Washing
                    | Self::Drying
                    | Self::Ironing
                    | Self::ReadyForPickup
                    | Self::Cancelled
            ),
            Self::Washing => matches!(
                next,
                Self::Drying | Self::Ironing | Self::ReadyForPickup | Self::Cancelled
            ),
            Self::Drying => matches!(next, Self::Ironing | Self::ReadyForPickup | Self::Cancelled),
            Self::Ironing => matches!(next, Self::ReadyForPickup | Self::Cancelled),
            Self::ReadyForPickup => matches!(next, Self::Completed | Self::Cancelled),
            Self::Completed | Self::Cancelled => false,
        }
    }

    pub fn validate_transition(self, next: Self) -> Result<Self, DomainError> {
        if self.can_transition_to(next) {
            Ok(next)
        } else {
            Err(DomainError::InvalidStatusTransition {
                from: self,
                to: next,
            })
        }
    }
}

impl fmt::Display for OrderStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for OrderStatus {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "received" => Ok(Self::Received),
            "washing" => Ok(Self::Washing),
            "drying" => Ok(Self::Drying),
            "ironing" => Ok(Self::Ironing),
            "ready_for_pickup" => Ok(Self::ReadyForPickup),
            "completed" => Ok(Self::Completed),
            "cancelled" => Ok(Self::Cancelled),
            other => Err(DomainError::Validation {
                field: "status",
                reason: format!("unsupported order status '{other}'"),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OrderNumber(String);

impl OrderNumber {
    pub fn new(raw: &str) -> Result<Self, DomainError> {
        Ok(Self(validate_non_empty("order_number", raw)?))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for OrderNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderItem {
    pub id: OrderItemId,
    pub business_id: BusinessId,
    pub order_id: OrderId,
    pub service_id: ServiceId,
    pub service_name_snapshot: String,
    pub pricing_unit_snapshot: PricingUnit,
    pub unit_price_snapshot: Money,
    pub quantity: Quantity,
    pub subtotal: Money,
    pub created_at: DateTime<Utc>,
}

impl OrderItem {
    pub fn from_service_snapshot(
        id: OrderItemId,
        order_id: OrderId,
        business_id: BusinessId,
        service: &LaundryService,
        quantity: Quantity,
        created_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        ensure_same_business(business_id, service.business_id)?;
        let subtotal = calculate_line_subtotal(service.unit_price, service.pricing_unit, quantity)?;
        Ok(Self {
            id,
            business_id,
            order_id,
            service_id: service.id,
            service_name_snapshot: service.name.clone(),
            pricing_unit_snapshot: service.pricing_unit,
            unit_price_snapshot: service.unit_price,
            quantity,
            subtotal,
            created_at,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderTotals {
    pub items_subtotal: Money,
    pub additional_charges: Money,
    pub discount: Money,
    pub total: Money,
}

pub fn calculate_order_totals(
    business_id: BusinessId,
    items: &[OrderItem],
    additional_charges: Money,
    discount: Money,
    currency: CurrencyCode,
) -> Result<OrderTotals, DomainError> {
    if items.is_empty() {
        return Err(DomainError::EmptyOrderItems);
    }

    let mut items_subtotal = Money::zero(currency);
    for item in items {
        ensure_same_business(business_id, item.business_id)?;
        items_subtotal = items_subtotal.checked_add(item.subtotal)?;
    }

    let gross = items_subtotal.checked_add(additional_charges)?;
    if discount.currency() != gross.currency() {
        return Err(DomainError::CurrencyMismatch {
            expected: gross.currency(),
            actual: discount.currency(),
        });
    }
    if discount.amount_minor() > gross.amount_minor() {
        return Err(DomainError::DiscountExceedsGrossAmount {
            gross_minor: gross.amount_minor(),
            discount_minor: discount.amount_minor(),
        });
    }

    let total = gross.checked_sub(discount)?;
    Ok(OrderTotals {
        items_subtotal,
        additional_charges,
        discount,
        total,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    pub id: OrderId,
    pub business_id: BusinessId,
    pub customer_id: CustomerId,
    pub order_number: OrderNumber,
    pub status: OrderStatus,
    pub items_subtotal: Money,
    pub additional_charges: Money,
    pub discount_amount: Money,
    pub total_amount: Money,
    pub notes: Option<String>,
    pub estimated_completion_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub cancelled_at: Option<DateTime<Utc>>,
    pub created_by: UserId,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderStatusHistory {
    pub id: OrderStatusHistoryId,
    pub business_id: BusinessId,
    pub order_id: OrderId,
    pub from_status: Option<OrderStatus>,
    pub to_status: OrderStatus,
    pub changed_by: UserId,
    pub note: Option<String>,
    pub changed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentMethod {
    Cash,
    BankTransfer,
}

impl PaymentMethod {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cash => "cash",
            Self::BankTransfer => "bank_transfer",
        }
    }
}

impl fmt::Display for PaymentMethod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PaymentMethod {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "cash" => Ok(Self::Cash),
            "bank_transfer" => Ok(Self::BankTransfer),
            other => Err(DomainError::Validation {
                field: "payment_method",
                reason: format!("unsupported payment method '{other}'"),
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentStatus {
    Succeeded,
    Voided,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Payment {
    pub id: PaymentId,
    pub business_id: BusinessId,
    pub order_id: OrderId,
    pub amount: Money,
    pub method: PaymentMethod,
    pub status: PaymentStatus,
    pub idempotency_key: String,
    pub reference_note: Option<String>,
    pub recorded_by: UserId,
    pub paid_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutstandingBalance {
    pub total_paid: Money,
    pub outstanding: Money,
}

pub fn calculate_outstanding_balance(
    order_total: Money,
    successful_payments: &[Money],
) -> Result<OutstandingBalance, DomainError> {
    let mut total_paid = Money::zero(order_total.currency());
    for payment in successful_payments {
        total_paid = total_paid.checked_add(*payment)?;
    }

    if total_paid.amount_minor() > order_total.amount_minor() {
        return Err(DomainError::OverpaymentNotAllowed {
            outstanding_minor: order_total.amount_minor(),
            attempted_minor: total_paid.amount_minor(),
        });
    }

    let outstanding = order_total.checked_sub(total_paid)?;
    Ok(OutstandingBalance {
        total_paid,
        outstanding,
    })
}

/// Validates a new payment against the current order total and already-paid total,
/// enforcing the MVP no-overpayment policy and returning the new remaining balance.
pub fn validate_new_payment(
    order_total: Money,
    existing_paid: Money,
    payment_amount: Money,
) -> Result<Money, DomainError> {
    if payment_amount.amount_minor() <= 0 {
        return Err(DomainError::NonPositivePaymentAmount(
            payment_amount.amount_minor(),
        ));
    }

    let current_outstanding = order_total.checked_sub(existing_paid)?;
    if payment_amount.currency() != current_outstanding.currency() {
        return Err(DomainError::CurrencyMismatch {
            expected: current_outstanding.currency(),
            actual: payment_amount.currency(),
        });
    }

    if payment_amount.amount_minor() > current_outstanding.amount_minor() {
        return Err(DomainError::OverpaymentNotAllowed {
            outstanding_minor: current_outstanding.amount_minor(),
            attempted_minor: payment_amount.amount_minor(),
        });
    }

    current_outstanding.checked_sub(payment_amount)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditLog {
    pub id: AuditLogId,
    pub business_id: BusinessId,
    pub actor_user_id: Option<UserId>,
    pub entity_type: String,
    pub entity_id: String,
    pub action: String,
    pub metadata: Value,
    pub created_at: DateTime<Utc>,
}
