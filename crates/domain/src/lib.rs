//! Core domain layer for Lavora.
//!
//! Contains pure entities, strongly-typed identifiers, integer monetary value
//! objects, order pricing/balance calculations, and status transition rules.
//! This crate intentionally has zero HTTP, database, or frontend dependencies.

pub mod auth;
pub mod entities;
pub mod error;
pub mod ids;
pub mod money;

pub use auth::{
    AuthSession, MAX_EMAIL_LEN, MAX_NAME_LEN, MAX_PASSWORD_LEN, MIN_PASSWORD_LEN, Permission,
    authorize_role, normalize_and_validate_email, validate_password_strength, validate_person_name,
};
pub use entities::{
    AuditLog, Business, Customer, LaundryService, Order, OrderItem, OrderNumber, OrderStatus,
    OrderStatusHistory, OrderTotals, OutstandingBalance, Payment, PaymentMethod, PaymentStatus,
    User, UserRole, calculate_order_totals, calculate_outstanding_balance, ensure_same_business,
    validate_new_payment,
};
pub use error::DomainError;
pub use ids::{
    AuditLogId, BusinessId, CustomerId, OrderId, OrderItemId, OrderStatusHistoryId, PaymentId,
    ServiceId, SessionId, UserId,
};
pub use money::{
    CurrencyCode, Money, PricingUnit, QUANTITY_SCALE, Quantity, calculate_line_subtotal,
};

pub const LAYER_NAME: &str = "domain";

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    fn sample_service(
        business_id: BusinessId,
        unit: PricingUnit,
        price_idr: i64,
    ) -> Result<LaundryService, DomainError> {
        let now = Utc::now();
        Ok(LaundryService {
            id: ServiceId::new(),
            business_id,
            name: "Cuci Lipat".to_owned(),
            description: None,
            pricing_unit: unit,
            unit_price: Money::idr(price_idr)?,
            is_active: true,
            created_at: now,
            updated_at: now,
        })
    }

    #[test]
    fn money_rejects_negative_values_and_supports_checked_math() -> Result<(), DomainError> {
        assert_eq!(Money::idr(-1), Err(DomainError::NegativeAmount(-1)));

        let a = Money::idr(15_000)?;
        let b = Money::idr(5_000)?;
        assert_eq!(a.checked_add(b)?.amount_minor(), 20_000);
        assert_eq!(a.checked_sub(b)?.amount_minor(), 10_000);
        assert_eq!(b.checked_sub(a), Err(DomainError::NegativeAmount(-10_000)));
        Ok(())
    }

    #[test]
    fn line_subtotal_uses_exact_integer_half_up_math() -> Result<(), DomainError> {
        let price_per_kg = Money::idr(7_000)?;
        let qty_2_5_kg = Quantity::from_grams(2_500)?;
        assert_eq!(
            calculate_line_subtotal(price_per_kg, PricingUnit::Kilogram, qty_2_5_kg)?
                .amount_minor(),
            17_500
        );

        let qty_1_333_kg = Quantity::from_grams(1_333)?;
        assert_eq!(
            calculate_line_subtotal(price_per_kg, PricingUnit::Kilogram, qty_1_333_kg)?
                .amount_minor(),
            9_331
        );

        let price_per_item = Money::idr(15_000)?;
        let qty_3_items = Quantity::from_whole_count(3)?;
        assert_eq!(
            calculate_line_subtotal(price_per_item, PricingUnit::Item, qty_3_items)?.amount_minor(),
            45_000
        );

        assert_eq!(
            Quantity::from_milli_units(1_500, PricingUnit::Item),
            Err(DomainError::FractionalUnitNotAllowed {
                unit: PricingUnit::Item,
                milli_units: 1_500,
            })
        );
        assert_eq!(
            Quantity::from_grams(0),
            Err(DomainError::InvalidQuantity(0))
        );
        Ok(())
    }

    #[test]
    fn order_totals_enforce_non_empty_items_and_discount_bounds() -> Result<(), DomainError> {
        let business_id = BusinessId::new();
        let order_id = OrderId::new();
        let now = Utc::now();

        assert_eq!(
            calculate_order_totals(
                business_id,
                &[],
                Money::zero(CurrencyCode::Idr),
                Money::zero(CurrencyCode::Idr),
                CurrencyCode::Idr,
            ),
            Err(DomainError::EmptyOrderItems)
        );

        let kg_service = sample_service(business_id, PricingUnit::Kilogram, 8_000)?;
        let item_service = sample_service(business_id, PricingUnit::Item, 20_000)?;

        let items = vec![
            OrderItem::from_service_snapshot(
                OrderItemId::new(),
                order_id,
                business_id,
                &kg_service,
                Quantity::from_grams(2_500)?,
                now,
            )?,
            OrderItem::from_service_snapshot(
                OrderItemId::new(),
                order_id,
                business_id,
                &item_service,
                Quantity::from_whole_count(1)?,
                now,
            )?,
        ];

        let totals = calculate_order_totals(
            business_id,
            &items,
            Money::idr(5_000)?,
            Money::idr(3_000)?,
            CurrencyCode::Idr,
        )?;
        assert_eq!(totals.items_subtotal.amount_minor(), 40_000);
        assert_eq!(totals.total.amount_minor(), 42_000);

        assert_eq!(
            calculate_order_totals(
                business_id,
                &items,
                Money::zero(CurrencyCode::Idr),
                Money::idr(45_000)?,
                CurrencyCode::Idr,
            ),
            Err(DomainError::DiscountExceedsGrossAmount {
                gross_minor: 40_000,
                discount_minor: 45_000,
            })
        );
        Ok(())
    }

    #[test]
    fn order_item_and_totals_reject_cross_business_access() -> Result<(), DomainError> {
        let business_a = BusinessId::new();
        let business_b = BusinessId::new();
        let service_b = sample_service(business_b, PricingUnit::Kilogram, 10_000)?;

        let result = OrderItem::from_service_snapshot(
            OrderItemId::new(),
            OrderId::new(),
            business_a,
            &service_b,
            Quantity::from_grams(1_000)?,
            Utc::now(),
        );
        assert_eq!(result, Err(DomainError::CrossBusinessAccessDenied));
        Ok(())
    }

    #[test]
    fn status_transitions_enforce_forward_flow_and_terminal_states() {
        assert!(OrderStatus::Received.can_transition_to(OrderStatus::Washing));
        assert!(OrderStatus::Received.can_transition_to(OrderStatus::Ironing));
        assert!(OrderStatus::Received.can_transition_to(OrderStatus::Cancelled));
        assert!(OrderStatus::ReadyForPickup.can_transition_to(OrderStatus::Completed));

        assert!(!OrderStatus::Received.can_transition_to(OrderStatus::Received));
        assert!(!OrderStatus::Received.can_transition_to(OrderStatus::Completed));
        assert!(!OrderStatus::ReadyForPickup.can_transition_to(OrderStatus::Washing));
        assert!(!OrderStatus::Completed.can_transition_to(OrderStatus::Cancelled));
        assert!(!OrderStatus::Cancelled.can_transition_to(OrderStatus::Received));

        assert_eq!(
            OrderStatus::Completed.validate_transition(OrderStatus::Washing),
            Err(DomainError::InvalidStatusTransition {
                from: OrderStatus::Completed,
                to: OrderStatus::Washing,
            })
        );
    }

    #[test]
    fn payment_validation_supports_partial_payments_and_rejects_overpayment()
    -> Result<(), DomainError> {
        let total = Money::idr(50_000)?;

        let remaining_after_dp =
            validate_new_payment(total, Money::zero(CurrencyCode::Idr), Money::idr(20_000)?)?;
        assert_eq!(remaining_after_dp.amount_minor(), 30_000);

        let remaining_after_payoff =
            validate_new_payment(total, Money::idr(20_000)?, Money::idr(30_000)?)?;
        assert!(remaining_after_payoff.is_zero());

        assert_eq!(
            validate_new_payment(total, Money::idr(20_000)?, Money::idr(35_000)?),
            Err(DomainError::OverpaymentNotAllowed {
                outstanding_minor: 30_000,
                attempted_minor: 35_000,
            })
        );
        assert_eq!(
            validate_new_payment(total, Money::zero(CurrencyCode::Idr), Money::idr(0)?),
            Err(DomainError::NonPositivePaymentAmount(0))
        );

        let balance =
            calculate_outstanding_balance(total, &[Money::idr(20_000)?, Money::idr(10_000)?])?;
        assert_eq!(balance.total_paid.amount_minor(), 30_000);
        assert_eq!(balance.outstanding.amount_minor(), 20_000);
        Ok(())
    }
}
