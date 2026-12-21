use chrono::NaiveDate;
use rust_decimal::Decimal;
use std::str::FromStr;

use crate::models::{Currency, ExchangeRate, PlatformEntry, PortfolioSnapshot};

/// Mock data service for development and testing
/// NOTE: This contains FAKE example data for demonstration purposes only
pub struct MockDataService;

impl MockDataService {
    /// Get the latest portfolio snapshot (fake data)
    pub fn get_latest_snapshot() -> PortfolioSnapshot {
        let date = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();

        let entries = vec![
            // Mix of currencies to simulate real portfolio
            PlatformEntry::new(
                "Platform A",
                Decimal::from_str("50000").unwrap(),
                Decimal::from_str("75000").unwrap(),
                Currency::CZK,
            ),
            PlatformEntry::new(
                "Platform B",
                Decimal::from_str("4500").unwrap(),
                Decimal::from_str("5400").unwrap(),
                Currency::EUR,
            ),
            PlatformEntry::new(
                "Platform C",
                Decimal::from_str("3000").unwrap(),
                Decimal::from_str("3800").unwrap(),
                Currency::USD,
            ),
            PlatformEntry::new(
                "Platform D",
                Decimal::from_str("200000").unwrap(),
                Decimal::from_str("180000").unwrap(),
                Currency::CZK,
            ),
            PlatformEntry::new(
                "Platform E",
                Decimal::from_str("2000").unwrap(),
                Decimal::from_str("2480").unwrap(),
                Currency::USD,
            ),
        ];

        let exchange_rates = Self::get_exchange_rates(date);

        PortfolioSnapshot::new(date, entries).with_exchange_rates(exchange_rates)
    }

    /// Get previous month's snapshot for comparison (fake data)
    pub fn get_previous_snapshot() -> PortfolioSnapshot {
        let date = NaiveDate::from_ymd_opt(2025, 11, 20).unwrap();

        let entries = vec![
            PlatformEntry::new(
                "Platform A",
                Decimal::from_str("50000").unwrap(),
                Decimal::from_str("72000").unwrap(),
                Currency::CZK,
            ),
            PlatformEntry::new(
                "Platform B",
                Decimal::from_str("4500").unwrap(),
                Decimal::from_str("5175").unwrap(),
                Currency::EUR,
            ),
            PlatformEntry::new(
                "Platform C",
                Decimal::from_str("3000").unwrap(),
                Decimal::from_str("3680").unwrap(),
                Currency::USD,
            ),
            PlatformEntry::new(
                "Platform D",
                Decimal::from_str("200000").unwrap(),
                Decimal::from_str("185000").unwrap(),
                Currency::CZK,
            ),
            PlatformEntry::new(
                "Platform E",
                Decimal::from_str("2000").unwrap(),
                Decimal::from_str("2400").unwrap(),
                Currency::USD,
            ),
        ];

        let exchange_rates = Self::get_exchange_rates(date);

        PortfolioSnapshot::new(date, entries).with_exchange_rates(exchange_rates)
    }

    /// Get exchange rates for a given date (fake data)
    fn get_exchange_rates(date: NaiveDate) -> Vec<ExchangeRate> {
        vec![
            // USD -> CZK
            ExchangeRate::new(
                date,
                Currency::USD,
                Currency::CZK,
                Decimal::from_str("23.5").unwrap(),
            ),
            // EUR -> CZK
            ExchangeRate::new(
                date,
                Currency::EUR,
                Currency::CZK,
                Decimal::from_str("25.2").unwrap(),
            ),
            // CZK -> USD
            ExchangeRate::new(
                date,
                Currency::CZK,
                Currency::USD,
                Decimal::from_str("0.0426").unwrap(),
            ),
            // CZK -> EUR
            ExchangeRate::new(
                date,
                Currency::CZK,
                Currency::EUR,
                Decimal::from_str("0.0397").unwrap(),
            ),
            // USD -> EUR
            ExchangeRate::new(
                date,
                Currency::USD,
                Currency::EUR,
                Decimal::from_str("0.93").unwrap(),
            ),
            // EUR -> USD
            ExchangeRate::new(
                date,
                Currency::EUR,
                Currency::USD,
                Decimal::from_str("1.075").unwrap(),
            ),
        ]
    }

    /// Get primary currency for display
    pub fn get_primary_currency() -> Currency {
        Currency::CZK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_latest_snapshot() {
        let snapshot = MockDataService::get_latest_snapshot();
        assert_eq!(snapshot.platform_count(), 5);
        let total_czk = snapshot.total_value_in_currency(Currency::CZK).unwrap();
        assert!(total_czk > Decimal::ZERO);
    }

    #[test]
    fn test_get_previous_snapshot() {
        let snapshot = MockDataService::get_previous_snapshot();
        assert_eq!(snapshot.platform_count(), 5);
        let total_czk = snapshot.total_value_in_currency(Currency::CZK).unwrap();
        assert!(total_czk > Decimal::ZERO);
    }

    #[test]
    fn test_snapshots_have_different_values() {
        let latest = MockDataService::get_latest_snapshot();
        let previous = MockDataService::get_previous_snapshot();
        let latest_czk = latest.total_value_in_currency(Currency::CZK).unwrap();
        let previous_czk = previous.total_value_in_currency(Currency::CZK).unwrap();
        assert_ne!(latest_czk, previous_czk);
    }
}
