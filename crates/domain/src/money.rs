use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::DomainError;

pub const QUANTITY_SCALE: i64 = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum CurrencyCode {
    Idr,
}

impl CurrencyCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idr => "IDR",
        }
    }
}

impl fmt::Display for CurrencyCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CurrencyCode {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "IDR" => Ok(Self::Idr),
            other => Err(DomainError::Validation {
                field: "currency_code",
                reason: format!("unsupported currency code '{other}'"),
            }),
        }
    }
}

/// Non-negative monetary amount represented strictly in integer minor units
/// (rupiah for IDR). Floating-point types are never used for money.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Money {
    amount_minor: i64,
    currency: CurrencyCode,
}

impl Money {
    pub fn new(amount_minor: i64, currency: CurrencyCode) -> Result<Self, DomainError> {
        if amount_minor < 0 {
            return Err(DomainError::NegativeAmount(amount_minor));
        }
        Ok(Self {
            amount_minor,
            currency,
        })
    }

    pub fn idr(amount_rupiah: i64) -> Result<Self, DomainError> {
        Self::new(amount_rupiah, CurrencyCode::Idr)
    }

    #[must_use]
    pub const fn zero(currency: CurrencyCode) -> Self {
        Self {
            amount_minor: 0,
            currency,
        }
    }

    #[must_use]
    pub const fn amount_minor(self) -> i64 {
        self.amount_minor
    }

    #[must_use]
    pub const fn currency(self) -> CurrencyCode {
        self.currency
    }

    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.amount_minor == 0
    }

    pub fn checked_add(self, other: Self) -> Result<Self, DomainError> {
        if self.currency != other.currency {
            return Err(DomainError::CurrencyMismatch {
                expected: self.currency,
                actual: other.currency,
            });
        }
        let amount_minor = self
            .amount_minor
            .checked_add(other.amount_minor)
            .ok_or(DomainError::MonetaryOverflow)?;
        Ok(Self {
            amount_minor,
            currency: self.currency,
        })
    }

    pub fn checked_sub(self, other: Self) -> Result<Self, DomainError> {
        if self.currency != other.currency {
            return Err(DomainError::CurrencyMismatch {
                expected: self.currency,
                actual: other.currency,
            });
        }
        let amount_minor = self
            .amount_minor
            .checked_sub(other.amount_minor)
            .ok_or(DomainError::MonetaryOverflow)?;
        if amount_minor < 0 {
            return Err(DomainError::NegativeAmount(amount_minor));
        }
        Ok(Self {
            amount_minor,
            currency: self.currency,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PricingUnit {
    Kilogram,
    Item,
    Package,
}

impl PricingUnit {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Kilogram => "kilogram",
            Self::Item => "item",
            Self::Package => "package",
        }
    }
}

impl fmt::Display for PricingUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PricingUnit {
    type Err = DomainError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "kilogram" => Ok(Self::Kilogram),
            "item" => Ok(Self::Item),
            "package" => Ok(Self::Package),
            other => Err(DomainError::Validation {
                field: "pricing_unit",
                reason: format!("unsupported pricing unit '{other}'"),
            }),
        }
    }
}

/// Positive integer quantity scaled by 1,000 (milli-units).
/// For `PricingUnit::Kilogram`, 1,000 milli-units = 1.000 kg (1,000 grams).
/// For `PricingUnit::Item` and `PricingUnit::Package`, values must be exact multiples of 1,000.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Quantity {
    milli_units: i64,
}

impl Quantity {
    pub fn from_grams(grams: i64) -> Result<Self, DomainError> {
        Self::from_milli_units(grams, PricingUnit::Kilogram)
    }

    pub fn from_whole_count(count: i64) -> Result<Self, DomainError> {
        if count <= 0 {
            return Err(DomainError::InvalidQuantity(count));
        }
        let milli_units = count
            .checked_mul(QUANTITY_SCALE)
            .ok_or(DomainError::MonetaryOverflow)?;
        Ok(Self { milli_units })
    }

    pub fn from_milli_units(milli_units: i64, unit: PricingUnit) -> Result<Self, DomainError> {
        if milli_units <= 0 {
            return Err(DomainError::InvalidQuantity(milli_units));
        }
        if unit != PricingUnit::Kilogram && milli_units % QUANTITY_SCALE != 0 {
            return Err(DomainError::FractionalUnitNotAllowed { unit, milli_units });
        }
        Ok(Self { milli_units })
    }

    #[must_use]
    pub const fn milli_units(self) -> i64 {
        self.milli_units
    }
}

/// Computes an order line subtotal using exact integer half-up rounding in `i128`
/// without floating-point arithmetic.
pub fn calculate_line_subtotal(
    unit_price: Money,
    unit: PricingUnit,
    quantity: Quantity,
) -> Result<Money, DomainError> {
    let validated = Quantity::from_milli_units(quantity.milli_units(), unit)?;
    let scale = i128::from(QUANTITY_SCALE);
    let half_scale = scale / 2;

    let numerator = i128::from(unit_price.amount_minor())
        .checked_mul(i128::from(validated.milli_units()))
        .and_then(|v| v.checked_add(half_scale))
        .ok_or(DomainError::MonetaryOverflow)?;

    let subtotal_minor =
        i64::try_from(numerator / scale).map_err(|_| DomainError::MonetaryOverflow)?;

    Money::new(subtotal_minor, unit_price.currency())
}
