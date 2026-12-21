use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::Currency;

/// Detailed platform status for a specific date
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlatformStatus {
    pub date: NaiveDate,
    pub platform: String,
    pub invested: Decimal,
    pub value: Decimal,
    pub cash: Decimal,
    pub currency: Currency,
    // Normalized values in multiple currencies
    pub usd_in: Decimal,
    pub usd_cur: Decimal,
    pub eur_in: Decimal,
    pub eur_cur: Decimal,
}

impl PlatformStatus {
    /// Create a new platform status entry
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        date: NaiveDate,
        platform: impl Into<String>,
        invested: Decimal,
        value: Decimal,
        cash: Decimal,
        currency: Currency,
        usd_in: Decimal,
        usd_cur: Decimal,
        eur_in: Decimal,
        eur_cur: Decimal,
    ) -> Self {
        Self {
            date,
            platform: platform.into(),
            invested,
            value,
            cash,
            currency,
            usd_in,
            usd_cur,
            eur_in,
            eur_cur,
        }
    }

    /// Get the profit/loss
    pub fn profit_loss(&self) -> Decimal {
        self.value - self.invested
    }

    /// Get the profit/loss percentage
    pub fn profit_loss_percent(&self) -> Decimal {
        if self.invested > Decimal::ZERO {
            (self.profit_loss() / self.invested) * Decimal::from(100)
        } else {
            Decimal::ZERO
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_platform_status_new() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let invested = Decimal::from_str("10000.00").unwrap();
        let value = Decimal::from_str("12000.00").unwrap();
        let cash = Decimal::from_str("500.00").unwrap();
        let usd_in = Decimal::from_str("400.00").unwrap();
        let usd_cur = Decimal::from_str("480.00").unwrap();
        let eur_in = Decimal::from_str("370.00").unwrap();
        let eur_cur = Decimal::from_str("444.00").unwrap();

        let status = PlatformStatus::new(
            date,
            "Test Platform",
            invested,
            value,
            cash,
            Currency::CZK,
            usd_in,
            usd_cur,
            eur_in,
            eur_cur,
        );

        assert_eq!(status.date, date);
        assert_eq!(status.platform, "Test Platform");
        assert_eq!(status.invested, invested);
        assert_eq!(status.value, value);
        assert_eq!(status.cash, cash);
        assert_eq!(status.currency, Currency::CZK);
        assert_eq!(status.usd_in, usd_in);
        assert_eq!(status.usd_cur, usd_cur);
        assert_eq!(status.eur_in, eur_in);
        assert_eq!(status.eur_cur, eur_cur);
    }

    #[test]
    fn test_platform_status_profit_loss() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let invested = Decimal::from_str("10000.00").unwrap();
        let value = Decimal::from_str("12000.00").unwrap();

        let status = PlatformStatus::new(
            date,
            "Test",
            invested,
            value,
            Decimal::ZERO,
            Currency::CZK,
            Decimal::ZERO,
            Decimal::ZERO,
            Decimal::ZERO,
            Decimal::ZERO,
        );

        assert_eq!(status.profit_loss(), Decimal::from_str("2000.00").unwrap());
    }

    #[test]
    fn test_platform_status_profit_loss_percent() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let invested = Decimal::from_str("10000.00").unwrap();
        let value = Decimal::from_str("12000.00").unwrap();

        let status = PlatformStatus::new(
            date,
            "Test",
            invested,
            value,
            Decimal::ZERO,
            Currency::CZK,
            Decimal::ZERO,
            Decimal::ZERO,
            Decimal::ZERO,
            Decimal::ZERO,
        );

        // (12000 - 10000) / 10000 * 100 = 20%
        assert_eq!(
            status.profit_loss_percent(),
            Decimal::from_str("20.00").unwrap()
        );
    }

    #[test]
    fn test_platform_status_loss() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let invested = Decimal::from_str("10000.00").unwrap();
        let value = Decimal::from_str("8000.00").unwrap();

        let status = PlatformStatus::new(
            date,
            "Test",
            invested,
            value,
            Decimal::ZERO,
            Currency::CZK,
            Decimal::ZERO,
            Decimal::ZERO,
            Decimal::ZERO,
            Decimal::ZERO,
        );

        assert_eq!(status.profit_loss(), Decimal::from_str("-2000.00").unwrap());
        assert_eq!(
            status.profit_loss_percent(),
            Decimal::from_str("-20.00").unwrap()
        );
    }

    #[test]
    fn test_platform_status_serialization() {
        let date = NaiveDate::from_ymd_opt(2022, 4, 20).unwrap();
        let invested = Decimal::from_str("720.00").unwrap();
        let value = Decimal::from_str("725.83").unwrap();
        let cash = Decimal::from_str("5.83").unwrap();

        let status = PlatformStatus::new(
            date,
            "Estateguru",
            invested,
            value,
            cash,
            Currency::EUR,
            Decimal::from_str("781.17").unwrap(),
            Decimal::from_str("787.50").unwrap(),
            Decimal::from_str("720.00").unwrap(),
            Decimal::from_str("725.83").unwrap(),
        );

        let json = serde_json::to_string(&status).unwrap();
        let deserialized: PlatformStatus = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, status);
    }
}
