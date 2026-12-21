use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::Currency;

/// Dividend payment record
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dividend {
    pub date: NaiveDate,
    pub ticker: String,
    pub amount: Decimal,
    pub currency: Currency,
    pub tax: Decimal,
    pub tax_currency: Currency,
    pub platform: String,
}

impl Dividend {
    /// Create a new dividend record
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        date: NaiveDate,
        ticker: impl Into<String>,
        amount: Decimal,
        currency: Currency,
        tax: Decimal,
        tax_currency: Currency,
        platform: impl Into<String>,
    ) -> Self {
        Self {
            date,
            ticker: ticker.into(),
            amount,
            currency,
            tax,
            tax_currency,
            platform: platform.into(),
        }
    }

    /// Get the net amount after tax
    pub fn net_amount(&self) -> Decimal {
        if self.currency == self.tax_currency {
            self.amount - self.tax
        } else {
            // If currencies differ, just return gross amount
            // (conversion would require exchange rate)
            self.amount
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_dividend_new() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 24).unwrap();
        let amount = Decimal::from_str("10.50").unwrap();
        let tax = Decimal::from_str("1.58").unwrap();
        let dividend = Dividend::new(
            date,
            "CSCO",
            amount,
            Currency::USD,
            tax,
            Currency::USD,
            "Morgan&Stanley",
        );

        assert_eq!(dividend.date, date);
        assert_eq!(dividend.ticker, "CSCO");
        assert_eq!(dividend.amount, amount);
        assert_eq!(dividend.currency, Currency::USD);
        assert_eq!(dividend.tax, tax);
        assert_eq!(dividend.tax_currency, Currency::USD);
        assert_eq!(dividend.platform, "Morgan&Stanley");
    }

    #[test]
    fn test_dividend_net_amount_same_currency() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 24).unwrap();
        let amount = Decimal::from_str("10.00").unwrap();
        let tax = Decimal::from_str("1.50").unwrap();
        let dividend = Dividend::new(
            date,
            "AAPL",
            amount,
            Currency::USD,
            tax,
            Currency::USD,
            "Test",
        );

        assert_eq!(dividend.net_amount(), Decimal::from_str("8.50").unwrap());
    }

    #[test]
    fn test_dividend_net_amount_different_currency() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 24).unwrap();
        let amount = Decimal::from_str("10.00").unwrap();
        let tax = Decimal::from_str("1.50").unwrap();
        let dividend = Dividend::new(
            date,
            "TEST",
            amount,
            Currency::USD,
            tax,
            Currency::EUR,
            "Test",
        );

        // Different currencies - returns gross amount
        assert_eq!(dividend.net_amount(), amount);
    }

    #[test]
    fn test_dividend_serialization() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 24).unwrap();
        let amount = Decimal::from_str("5.80").unwrap();
        let tax = Decimal::from_str("0.87").unwrap();
        let dividend = Dividend::new(
            date,
            "CSCO",
            amount,
            Currency::USD,
            tax,
            Currency::USD,
            "Morgan&Stanley",
        );

        let json = serde_json::to_string(&dividend).unwrap();
        let deserialized: Dividend = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, dividend);
    }
}
