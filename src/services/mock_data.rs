use chrono::NaiveDate;
use rust_decimal::Decimal;
use std::str::FromStr;

use crate::models::{Currency, PlatformEntry, PortfolioSnapshot};

/// Mock data service for development and testing
/// NOTE: This contains FAKE example data for demonstration purposes only
pub struct MockDataService;

impl MockDataService {
    /// Get the latest portfolio snapshot (fake data)
    pub fn get_latest_snapshot() -> PortfolioSnapshot {
        let date = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();

        let entries = vec![
            PlatformEntry::new(
                "Platform A",
                Decimal::from_str("50000").unwrap(),
                Decimal::from_str("75000").unwrap(),
            )
            .with_usd(
                Decimal::from_str("2000").unwrap(),
                Decimal::from_str("3000").unwrap(),
            )
            .with_eur(
                Decimal::from_str("1850").unwrap(),
                Decimal::from_str("2775").unwrap(),
            ),
            PlatformEntry::new(
                "Platform B",
                Decimal::from_str("100000").unwrap(),
                Decimal::from_str("120000").unwrap(),
            )
            .with_eur(
                Decimal::from_str("4500").unwrap(),
                Decimal::from_str("5400").unwrap(),
            ),
            PlatformEntry::new(
                "Platform C",
                Decimal::from_str("75000").unwrap(),
                Decimal::from_str("95000").unwrap(),
            )
            .with_usd(
                Decimal::from_str("3000").unwrap(),
                Decimal::from_str("3800").unwrap(),
            )
            .with_eur(
                Decimal::from_str("2775").unwrap(),
                Decimal::from_str("3515").unwrap(),
            ),
            PlatformEntry::new(
                "Platform D",
                Decimal::from_str("200000").unwrap(),
                Decimal::from_str("180000").unwrap(),
            )
            .with_eur(
                Decimal::from_str("9000").unwrap(),
                Decimal::from_str("8100").unwrap(),
            ),
            PlatformEntry::new(
                "Platform E",
                Decimal::from_str("50000").unwrap(),
                Decimal::from_str("62000").unwrap(),
            )
            .with_usd(
                Decimal::from_str("2000").unwrap(),
                Decimal::from_str("2480").unwrap(),
            )
            .with_eur(
                Decimal::from_str("1850").unwrap(),
                Decimal::from_str("2294").unwrap(),
            ),
        ];

        PortfolioSnapshot::new(date, entries)
    }

    /// Get previous month's snapshot for comparison (fake data)
    pub fn get_previous_snapshot() -> PortfolioSnapshot {
        let date = NaiveDate::from_ymd_opt(2025, 11, 20).unwrap();

        let entries = vec![
            PlatformEntry::new(
                "Platform A",
                Decimal::from_str("50000").unwrap(),
                Decimal::from_str("72000").unwrap(),
            )
            .with_usd(
                Decimal::from_str("2000").unwrap(),
                Decimal::from_str("2880").unwrap(),
            )
            .with_eur(
                Decimal::from_str("1850").unwrap(),
                Decimal::from_str("2664").unwrap(),
            ),
            PlatformEntry::new(
                "Platform B",
                Decimal::from_str("100000").unwrap(),
                Decimal::from_str("115000").unwrap(),
            )
            .with_eur(
                Decimal::from_str("4500").unwrap(),
                Decimal::from_str("5175").unwrap(),
            ),
            PlatformEntry::new(
                "Platform C",
                Decimal::from_str("75000").unwrap(),
                Decimal::from_str("92000").unwrap(),
            )
            .with_usd(
                Decimal::from_str("3000").unwrap(),
                Decimal::from_str("3680").unwrap(),
            )
            .with_eur(
                Decimal::from_str("2775").unwrap(),
                Decimal::from_str("3404").unwrap(),
            ),
            PlatformEntry::new(
                "Platform D",
                Decimal::from_str("200000").unwrap(),
                Decimal::from_str("185000").unwrap(),
            )
            .with_eur(
                Decimal::from_str("9000").unwrap(),
                Decimal::from_str("8325").unwrap(),
            ),
            PlatformEntry::new(
                "Platform E",
                Decimal::from_str("50000").unwrap(),
                Decimal::from_str("60000").unwrap(),
            )
            .with_usd(
                Decimal::from_str("2000").unwrap(),
                Decimal::from_str("2400").unwrap(),
            )
            .with_eur(
                Decimal::from_str("1850").unwrap(),
                Decimal::from_str("2220").unwrap(),
            ),
        ];

        PortfolioSnapshot::new(date, entries)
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
        assert!(snapshot.total_czk > Decimal::ZERO);
    }

    #[test]
    fn test_get_previous_snapshot() {
        let snapshot = MockDataService::get_previous_snapshot();
        assert_eq!(snapshot.platform_count(), 5);
        assert!(snapshot.total_czk > Decimal::ZERO);
    }

    #[test]
    fn test_snapshots_have_different_values() {
        let latest = MockDataService::get_latest_snapshot();
        let previous = MockDataService::get_previous_snapshot();
        assert_ne!(latest.total_czk, previous.total_czk);
    }
}
