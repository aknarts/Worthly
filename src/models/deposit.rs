use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::Currency;

/// Deposit transaction record
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deposit {
    pub date: NaiveDate,
    pub platform: String,
    pub amount: Decimal,
    pub currency: Currency,
}

impl Deposit {
    /// Create a new deposit record
    pub fn new(
        date: NaiveDate,
        platform: impl Into<String>,
        amount: Decimal,
        currency: Currency,
    ) -> Self {
        Self {
            date,
            platform: platform.into(),
            amount,
            currency,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_deposit_new() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 15).unwrap();
        let amount = Decimal::from_str("5000.00").unwrap();
        let deposit = Deposit::new(date, "Morgan&Stanley", amount, Currency::USD);

        assert_eq!(deposit.date, date);
        assert_eq!(deposit.platform, "Morgan&Stanley");
        assert_eq!(deposit.amount, amount);
        assert_eq!(deposit.currency, Currency::USD);
    }

    #[test]
    fn test_deposit_serialization() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 15).unwrap();
        let amount = Decimal::from_str("1000.00").unwrap();
        let deposit = Deposit::new(date, "Bitstamp", amount, Currency::EUR);

        let json = serde_json::to_string(&deposit).unwrap();
        let deserialized: Deposit = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, deposit);
    }
}
