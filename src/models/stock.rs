use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::Currency;

/// Stock holding type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StockType {
    ESPP,    // Employee Stock Purchase Plan
    RSU,     // Restricted Stock Units
    DROP,    // Dividend Reinvestment Plan
    Regular, // Regular purchase
}

impl StockType {
    /// Get a human-readable name for the stock type
    pub fn name(&self) -> &'static str {
        match self {
            StockType::ESPP => "ESPP",
            StockType::RSU => "RSU",
            StockType::DROP => "DROP",
            StockType::Regular => "Regular",
        }
    }

    /// Get a full description
    pub fn description(&self) -> &'static str {
        match self {
            StockType::ESPP => "Employee Stock Purchase Plan",
            StockType::RSU => "Restricted Stock Units",
            StockType::DROP => "Dividend Reinvestment Plan",
            StockType::Regular => "Regular Purchase",
        }
    }
}

/// Individual stock holding record
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StockHolding {
    pub date: NaiveDate,
    pub platform: String,
    pub ticker: String,
    pub amount: Decimal,
    pub purchase_price: Decimal,
    pub currency: Currency,
    pub holding_type: StockType,
    pub market: String,
    pub current_price: Option<Decimal>,
}

impl StockHolding {
    /// Create a new stock holding
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        date: NaiveDate,
        platform: impl Into<String>,
        ticker: impl Into<String>,
        amount: Decimal,
        purchase_price: Decimal,
        currency: Currency,
        holding_type: StockType,
        market: impl Into<String>,
    ) -> Self {
        Self {
            date,
            platform: platform.into(),
            ticker: ticker.into(),
            amount,
            purchase_price,
            currency,
            holding_type,
            market: market.into(),
            current_price: None,
        }
    }

    /// Set the current price
    pub fn with_current_price(mut self, price: Decimal) -> Self {
        self.current_price = Some(price);
        self
    }

    /// Get the cost basis (total purchase cost)
    pub fn cost_basis(&self) -> Decimal {
        self.amount * self.purchase_price
    }

    /// Get the current value
    pub fn current_value(&self) -> Option<Decimal> {
        self.current_price.map(|price| self.amount * price)
    }

    /// Get the unrealized gain/loss
    pub fn unrealized_gain_loss(&self) -> Option<Decimal> {
        self.current_value().map(|value| value - self.cost_basis())
    }

    /// Get the unrealized gain/loss percentage
    pub fn unrealized_gain_loss_percent(&self) -> Option<Decimal> {
        self.unrealized_gain_loss().map(|gain_loss| {
            let cost = self.cost_basis();
            if cost > Decimal::ZERO {
                (gain_loss / cost) * Decimal::from(100)
            } else {
                Decimal::ZERO
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_stock_type_name() {
        assert_eq!(StockType::ESPP.name(), "ESPP");
        assert_eq!(StockType::RSU.name(), "RSU");
        assert_eq!(StockType::DROP.name(), "DROP");
        assert_eq!(StockType::Regular.name(), "Regular");
    }

    #[test]
    fn test_stock_type_description() {
        assert_eq!(
            StockType::ESPP.description(),
            "Employee Stock Purchase Plan"
        );
        assert_eq!(StockType::RSU.description(), "Restricted Stock Units");
    }

    #[test]
    fn test_stock_holding_new() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let amount = Decimal::from_str("100").unwrap();
        let price = Decimal::from_str("50.00").unwrap();

        let holding = StockHolding::new(
            date,
            "Morgan&Stanley",
            "CSCO",
            amount,
            price,
            Currency::USD,
            StockType::ESPP,
            "NASDAQ",
        );

        assert_eq!(holding.date, date);
        assert_eq!(holding.platform, "Morgan&Stanley");
        assert_eq!(holding.ticker, "CSCO");
        assert_eq!(holding.amount, amount);
        assert_eq!(holding.purchase_price, price);
        assert_eq!(holding.currency, Currency::USD);
        assert_eq!(holding.holding_type, StockType::ESPP);
        assert_eq!(holding.market, "NASDAQ");
        assert_eq!(holding.current_price, None);
    }

    #[test]
    fn test_stock_holding_with_current_price() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let amount = Decimal::from_str("100").unwrap();
        let purchase_price = Decimal::from_str("50.00").unwrap();
        let current_price = Decimal::from_str("75.00").unwrap();

        let holding = StockHolding::new(
            date,
            "Test",
            "TEST",
            amount,
            purchase_price,
            Currency::USD,
            StockType::Regular,
            "NYSE",
        )
        .with_current_price(current_price);

        assert_eq!(holding.current_price, Some(current_price));
    }

    #[test]
    fn test_stock_holding_cost_basis() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let amount = Decimal::from_str("100").unwrap();
        let price = Decimal::from_str("50.00").unwrap();

        let holding = StockHolding::new(
            date,
            "Test",
            "TEST",
            amount,
            price,
            Currency::USD,
            StockType::Regular,
            "NYSE",
        );

        assert_eq!(holding.cost_basis(), Decimal::from_str("5000.00").unwrap());
    }

    #[test]
    fn test_stock_holding_current_value() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let amount = Decimal::from_str("100").unwrap();
        let purchase_price = Decimal::from_str("50.00").unwrap();
        let current_price = Decimal::from_str("75.00").unwrap();

        let holding = StockHolding::new(
            date,
            "Test",
            "TEST",
            amount,
            purchase_price,
            Currency::USD,
            StockType::Regular,
            "NYSE",
        )
        .with_current_price(current_price);

        assert_eq!(
            holding.current_value(),
            Some(Decimal::from_str("7500.00").unwrap())
        );
    }

    #[test]
    fn test_stock_holding_unrealized_gain() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let amount = Decimal::from_str("100").unwrap();
        let purchase_price = Decimal::from_str("50.00").unwrap();
        let current_price = Decimal::from_str("75.00").unwrap();

        let holding = StockHolding::new(
            date,
            "Test",
            "TEST",
            amount,
            purchase_price,
            Currency::USD,
            StockType::Regular,
            "NYSE",
        )
        .with_current_price(current_price);

        // Gain = (75 * 100) - (50 * 100) = 7500 - 5000 = 2500
        assert_eq!(
            holding.unrealized_gain_loss(),
            Some(Decimal::from_str("2500.00").unwrap())
        );
    }

    #[test]
    fn test_stock_holding_unrealized_loss() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let amount = Decimal::from_str("100").unwrap();
        let purchase_price = Decimal::from_str("50.00").unwrap();
        let current_price = Decimal::from_str("40.00").unwrap();

        let holding = StockHolding::new(
            date,
            "Test",
            "TEST",
            amount,
            purchase_price,
            Currency::USD,
            StockType::Regular,
            "NYSE",
        )
        .with_current_price(current_price);

        // Loss = (40 * 100) - (50 * 100) = 4000 - 5000 = -1000
        assert_eq!(
            holding.unrealized_gain_loss(),
            Some(Decimal::from_str("-1000.00").unwrap())
        );
    }

    #[test]
    fn test_stock_holding_gain_percent() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let amount = Decimal::from_str("100").unwrap();
        let purchase_price = Decimal::from_str("50.00").unwrap();
        let current_price = Decimal::from_str("75.00").unwrap();

        let holding = StockHolding::new(
            date,
            "Test",
            "TEST",
            amount,
            purchase_price,
            Currency::USD,
            StockType::Regular,
            "NYSE",
        )
        .with_current_price(current_price);

        // Gain % = (2500 / 5000) * 100 = 50%
        assert_eq!(
            holding.unrealized_gain_loss_percent(),
            Some(Decimal::from_str("50.00").unwrap())
        );
    }

    #[test]
    fn test_stock_holding_serialization() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let amount = Decimal::from_str("20").unwrap();
        let price = Decimal::from_str("26.63").unwrap();

        let holding = StockHolding::new(
            date,
            "Morgan&Stanley",
            "CSCO",
            amount,
            price,
            Currency::USD,
            StockType::ESPP,
            "NASDAQ",
        );

        let json = serde_json::to_string(&holding).unwrap();
        let deserialized: StockHolding = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, holding);
    }
}
