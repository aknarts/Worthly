use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Entry for a single platform in a portfolio snapshot
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlatformEntry {
    pub platform: String,
    pub invested_czk: Decimal,
    pub current_value_czk: Decimal,
    pub invested_usd: Option<Decimal>,
    pub current_value_usd: Option<Decimal>,
    pub invested_eur: Option<Decimal>,
    pub current_value_eur: Option<Decimal>,
}

impl PlatformEntry {
    /// Create a new platform entry (CZK only)
    pub fn new(
        platform: impl Into<String>,
        invested_czk: Decimal,
        current_value_czk: Decimal,
    ) -> Self {
        Self {
            platform: platform.into(),
            invested_czk,
            current_value_czk,
            invested_usd: None,
            current_value_usd: None,
            invested_eur: None,
            current_value_eur: None,
        }
    }

    /// Add USD values
    pub fn with_usd(mut self, invested: Decimal, current_value: Decimal) -> Self {
        self.invested_usd = Some(invested);
        self.current_value_usd = Some(current_value);
        self
    }

    /// Add EUR values
    pub fn with_eur(mut self, invested: Decimal, current_value: Decimal) -> Self {
        self.invested_eur = Some(invested);
        self.current_value_eur = Some(current_value);
        self
    }

    /// Get profit/loss in CZK
    pub fn profit_loss_czk(&self) -> Decimal {
        self.current_value_czk - self.invested_czk
    }

    /// Get profit/loss percentage
    pub fn profit_loss_percent(&self) -> Decimal {
        if self.invested_czk > Decimal::ZERO {
            (self.profit_loss_czk() / self.invested_czk) * Decimal::from(100)
        } else {
            Decimal::ZERO
        }
    }
}

/// Aggregated portfolio snapshot for a specific date
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortfolioSnapshot {
    pub date: NaiveDate,
    pub entries: Vec<PlatformEntry>,
    pub total_czk: Decimal,
    pub total_usd: Decimal,
    pub total_eur: Decimal,
}

impl PortfolioSnapshot {
    /// Create a new portfolio snapshot
    pub fn new(date: NaiveDate, entries: Vec<PlatformEntry>) -> Self {
        // Calculate totals
        let total_czk = entries.iter().map(|e| e.current_value_czk).sum();
        let total_usd = entries.iter().filter_map(|e| e.current_value_usd).sum();
        let total_eur = entries.iter().filter_map(|e| e.current_value_eur).sum();

        Self {
            date,
            entries,
            total_czk,
            total_usd,
            total_eur,
        }
    }

    /// Get total invested amount in CZK
    pub fn total_invested_czk(&self) -> Decimal {
        self.entries.iter().map(|e| e.invested_czk).sum()
    }

    /// Get total profit/loss in CZK
    pub fn total_profit_loss_czk(&self) -> Decimal {
        self.total_czk - self.total_invested_czk()
    }

    /// Get total profit/loss percentage
    pub fn total_profit_loss_percent(&self) -> Decimal {
        let invested = self.total_invested_czk();
        if invested > Decimal::ZERO {
            (self.total_profit_loss_czk() / invested) * Decimal::from(100)
        } else {
            Decimal::ZERO
        }
    }

    /// Get number of platforms
    pub fn platform_count(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_platform_entry_new() {
        let entry = PlatformEntry::new(
            "Test Platform",
            Decimal::from_str("10000").unwrap(),
            Decimal::from_str("12000").unwrap(),
        );

        assert_eq!(entry.platform, "Test Platform");
        assert_eq!(entry.invested_czk, Decimal::from_str("10000").unwrap());
        assert_eq!(entry.current_value_czk, Decimal::from_str("12000").unwrap());
        assert_eq!(entry.invested_usd, None);
        assert_eq!(entry.current_value_usd, None);
    }

    #[test]
    fn test_platform_entry_with_currencies() {
        let entry = PlatformEntry::new(
            "Test",
            Decimal::from_str("10000").unwrap(),
            Decimal::from_str("12000").unwrap(),
        )
        .with_usd(
            Decimal::from_str("400").unwrap(),
            Decimal::from_str("480").unwrap(),
        )
        .with_eur(
            Decimal::from_str("370").unwrap(),
            Decimal::from_str("444").unwrap(),
        );

        assert_eq!(entry.invested_usd, Some(Decimal::from_str("400").unwrap()));
        assert_eq!(
            entry.current_value_usd,
            Some(Decimal::from_str("480").unwrap())
        );
        assert_eq!(entry.invested_eur, Some(Decimal::from_str("370").unwrap()));
        assert_eq!(
            entry.current_value_eur,
            Some(Decimal::from_str("444").unwrap())
        );
    }

    #[test]
    fn test_platform_entry_profit_loss() {
        let entry = PlatformEntry::new(
            "Test",
            Decimal::from_str("10000").unwrap(),
            Decimal::from_str("12000").unwrap(),
        );

        assert_eq!(entry.profit_loss_czk(), Decimal::from_str("2000").unwrap());
        assert_eq!(
            entry.profit_loss_percent(),
            Decimal::from_str("20.00").unwrap()
        );
    }

    #[test]
    fn test_portfolio_snapshot_new() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let entries = vec![
            PlatformEntry::new(
                "Platform1",
                Decimal::from_str("10000").unwrap(),
                Decimal::from_str("12000").unwrap(),
            )
            .with_usd(
                Decimal::from_str("400").unwrap(),
                Decimal::from_str("480").unwrap(),
            ),
            PlatformEntry::new(
                "Platform2",
                Decimal::from_str("5000").unwrap(),
                Decimal::from_str("5500").unwrap(),
            )
            .with_usd(
                Decimal::from_str("200").unwrap(),
                Decimal::from_str("220").unwrap(),
            ),
        ];

        let snapshot = PortfolioSnapshot::new(date, entries);

        assert_eq!(snapshot.date, date);
        assert_eq!(snapshot.platform_count(), 2);
        assert_eq!(snapshot.total_czk, Decimal::from_str("17500").unwrap());
        assert_eq!(snapshot.total_usd, Decimal::from_str("700").unwrap());
    }

    #[test]
    fn test_portfolio_snapshot_totals() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let entries = vec![
            PlatformEntry::new(
                "Platform1",
                Decimal::from_str("10000").unwrap(),
                Decimal::from_str("12000").unwrap(),
            ),
            PlatformEntry::new(
                "Platform2",
                Decimal::from_str("5000").unwrap(),
                Decimal::from_str("6000").unwrap(),
            ),
        ];

        let snapshot = PortfolioSnapshot::new(date, entries);

        assert_eq!(
            snapshot.total_invested_czk(),
            Decimal::from_str("15000").unwrap()
        );
        assert_eq!(
            snapshot.total_profit_loss_czk(),
            Decimal::from_str("3000").unwrap()
        );
        assert_eq!(
            snapshot.total_profit_loss_percent(),
            Decimal::from_str("20.00").unwrap()
        );
    }

    #[test]
    fn test_portfolio_snapshot_serialization() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let entries = vec![PlatformEntry::new(
            "Test",
            Decimal::from_str("1000").unwrap(),
            Decimal::from_str("1200").unwrap(),
        )];

        let snapshot = PortfolioSnapshot::new(date, entries);

        let json = serde_json::to_string(&snapshot).unwrap();
        let deserialized: PortfolioSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, snapshot);
    }
}
