use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::currency::Currency;
use super::exchange::{rate_between, ExchangeRate};

/// A platform valuation in its original currency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlatformEntry {
    /// Platform name
    pub platform: String,
    /// Amount invested in native currency
    #[serde(serialize_with = "rust_decimal::serde::str_option::serialize")]
    pub invested_amount: Option<Decimal>,
    /// Ledger-derived display value supplied by the backend, never submitted as a saved amount.
    #[serde(default, skip_serializing)]
    pub invested_from_cash_flows: Option<InvestedFromCashFlows>,
    /// Current value in native currency
    #[serde(serialize_with = "rust_decimal::serde::str_option::serialize")]
    pub current_value_amount: Option<Decimal>,
    /// Native currency of this platform
    pub currency: Currency,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct InvestedFromCashFlows {
    #[serde(serialize_with = "rust_decimal::serde::str_option::serialize")]
    pub amount: Option<Decimal>,
}

impl PlatformEntry {
    /// Create a new platform entry
    pub fn new(
        platform: impl Into<String>,
        invested_amount: Decimal,
        current_value_amount: Decimal,
        currency: Currency,
    ) -> Self {
        Self {
            platform: platform.into(),
            invested_amount: Some(invested_amount),
            invested_from_cash_flows: None,
            current_value_amount: Some(current_value_amount),
            currency,
        }
    }

    pub fn effective_invested_amount(&self) -> Option<Decimal> {
        self.invested_from_cash_flows
            .map_or(self.invested_amount, |investment| investment.amount)
    }

    /// Get profit/loss in native currency
    pub fn profit_loss(&self) -> Option<Decimal> {
        self.current_value_amount?
            .checked_sub(self.effective_invested_amount()?)
    }

    /// Get profit/loss percentage
    pub fn profit_loss_percent(&self) -> Option<Decimal> {
        let invested = self.effective_invested_amount()?;
        let gain = self.profit_loss()?;
        if invested > Decimal::ZERO {
            gain.checked_div(invested)?.checked_mul(Decimal::from(100))
        } else {
            Some(Decimal::ZERO)
        }
    }

    /// Convert invested amount to target currency using exchange rates
    pub fn invested_in_currency(
        &self,
        target_currency: Currency,
        rates: &[ExchangeRate],
    ) -> Option<Decimal> {
        self.convert_amount(self.effective_invested_amount()?, target_currency, rates)
    }

    /// Convert current value to target currency using exchange rates
    pub fn current_value_in_currency(
        &self,
        target_currency: Currency,
        rates: &[ExchangeRate],
    ) -> Option<Decimal> {
        self.convert_amount(self.current_value_amount?, target_currency, rates)
    }

    /// Convert an amount from this entry's currency to target currency
    fn convert_amount(
        &self,
        amount: Decimal,
        target_currency: Currency,
        rates: &[ExchangeRate],
    ) -> Option<Decimal> {
        amount.checked_mul(rate_between(rates, self.currency, target_currency)?)
    }
}

/// Aggregated portfolio snapshot for a specific date
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortfolioSnapshot {
    /// Date of this snapshot
    pub date: NaiveDate,
    /// Platform entries
    pub entries: Vec<PlatformEntry>,
    /// Exchange rates for this date (for currency conversion)
    pub exchange_rates: Vec<ExchangeRate>,
}

impl PortfolioSnapshot {
    /// Create a new portfolio snapshot
    pub fn new(date: NaiveDate, entries: Vec<PlatformEntry>) -> Self {
        Self {
            date,
            entries,
            exchange_rates: Vec::new(),
        }
    }

    /// Create a snapshot with exchange rates
    pub fn with_exchange_rates(mut self, exchange_rates: Vec<ExchangeRate>) -> Self {
        self.exchange_rates = exchange_rates;
        self
    }

    /// Get total current value in target currency
    pub fn total_value_in_currency(&self, currency: Currency) -> Option<Decimal> {
        let mut total = Decimal::ZERO;
        for entry in &self.entries {
            let value = entry.current_value_in_currency(currency, &self.exchange_rates)?;
            total = total.checked_add(value)?;
        }
        Some(total)
    }

    /// Get total invested amount in target currency
    pub fn total_invested_in_currency(&self, currency: Currency) -> Option<Decimal> {
        let mut total = Decimal::ZERO;
        for entry in &self.entries {
            let value = entry.invested_in_currency(currency, &self.exchange_rates)?;
            total = total.checked_add(value)?;
        }
        Some(total)
    }

    /// Get total profit/loss in target currency
    pub fn total_profit_loss_in_currency(&self, currency: Currency) -> Option<Decimal> {
        let invested = self.total_invested_in_currency(currency)?;
        let current = self.total_value_in_currency(currency)?;
        current.checked_sub(invested)
    }

    /// Get total profit/loss percentage
    pub fn total_profit_loss_percent(&self, currency: Currency) -> Option<Decimal> {
        let invested = self.total_invested_in_currency(currency)?;
        let profit_loss = self.total_profit_loss_in_currency(currency)?;
        if invested > Decimal::ZERO {
            profit_loss
                .checked_div(invested)?
                .checked_mul(Decimal::from(100))
        } else {
            Some(Decimal::ZERO)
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

    #[test]
    fn saving_a_loaded_entry_keeps_the_saved_amount() {
        let entry: PlatformEntry = serde_json::from_value(serde_json::json!({
            "platform": "Synthetic",
            "invested_amount": "100",
            "invested_from_cash_flows": {"amount": "125"},
            "current_value_amount": "130",
            "currency": "CZK"
        }))
        .unwrap();
        assert_eq!(entry.effective_invested_amount(), Some(Decimal::from(125)));
        assert_eq!(entry.profit_loss(), Some(Decimal::from(5)));
        let saved = serde_json::to_value(entry).unwrap();
        assert_eq!(saved["invested_amount"], "100");
        assert!(saved.get("invested_from_cash_flows").is_none());
    }
    use std::str::FromStr;

    #[test]
    fn legacy_amounts_and_unknown_values_preserve_their_meaning() {
        let mut entry: PlatformEntry = serde_json::from_str(
            r#"{"platform":"Synthetic","invested_amount":10.25,"current_value_amount":20.50,"currency":"CZK"}"#,
        )
        .unwrap();
        assert_eq!(entry.invested_amount, Some(Decimal::new(1025, 2)));
        assert_eq!(entry.current_value_amount, Some(Decimal::new(2050, 2)));

        entry.current_value_amount = None;
        let stored = serde_json::to_value(&entry).unwrap();
        assert_eq!(stored["invested_amount"], "10.25");
        assert!(stored["current_value_amount"].is_null());
        assert_eq!(
            serde_json::from_value::<PlatformEntry>(stored).unwrap(),
            entry
        );
        assert_eq!(entry.current_value_in_currency(Currency::CZK, &[]), None);
        assert_eq!(entry.profit_loss_percent(), None);
    }

    #[test]
    fn test_platform_entry_new() {
        let entry = PlatformEntry::new(
            "Test Platform",
            Decimal::from_str("10000").unwrap(),
            Decimal::from_str("12000").unwrap(),
            Currency::CZK,
        );

        assert_eq!(entry.platform, "Test Platform");
        assert_eq!(
            entry.invested_amount,
            Some(Decimal::from_str("10000").unwrap())
        );
        assert_eq!(
            entry.current_value_amount,
            Some(Decimal::from_str("12000").unwrap())
        );
        assert_eq!(entry.currency, Currency::CZK);
    }

    #[test]
    fn test_platform_entry_profit_loss() {
        let entry = PlatformEntry::new(
            "Test",
            Decimal::from_str("10000").unwrap(),
            Decimal::from_str("12000").unwrap(),
            Currency::CZK,
        );

        assert_eq!(
            entry.profit_loss(),
            Some(Decimal::from_str("2000").unwrap())
        );
        assert_eq!(
            entry.profit_loss_percent(),
            Some(Decimal::from_str("20").unwrap())
        );
    }

    #[test]
    fn test_platform_entry_conversion() {
        let entry = PlatformEntry::new(
            "Test",
            Decimal::from_str("1000").unwrap(),
            Decimal::from_str("1200").unwrap(),
            Currency::USD,
        );

        // Create exchange rate USD -> CZK = 23.5
        let rates = vec![ExchangeRate::new(
            NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
            Currency::USD,
            Currency::CZK,
            Decimal::from_str("23.5").unwrap(),
        )];

        let invested_czk = entry.invested_in_currency(Currency::CZK, &rates).unwrap();
        let current_czk = entry
            .current_value_in_currency(Currency::CZK, &rates)
            .unwrap();

        assert_eq!(invested_czk, Decimal::from_str("23500").unwrap());
        assert_eq!(current_czk, Decimal::from_str("28200").unwrap());
    }

    #[test]
    fn test_platform_entry_same_currency() {
        let entry = PlatformEntry::new(
            "Test",
            Decimal::from_str("10000").unwrap(),
            Decimal::from_str("12000").unwrap(),
            Currency::CZK,
        );

        let rates = vec![];
        let invested = entry.invested_in_currency(Currency::CZK, &rates).unwrap();

        assert_eq!(invested, Decimal::from_str("10000").unwrap());
    }

    #[test]
    fn test_portfolio_snapshot_new() {
        let entries = vec![
            PlatformEntry::new(
                "Platform A",
                Decimal::from_str("10000").unwrap(),
                Decimal::from_str("12000").unwrap(),
                Currency::CZK,
            ),
            PlatformEntry::new(
                "Platform B",
                Decimal::from_str("5000").unwrap(),
                Decimal::from_str("6000").unwrap(),
                Currency::CZK,
            ),
        ];

        let snapshot =
            PortfolioSnapshot::new(NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(), entries);

        assert_eq!(snapshot.entries.len(), 2);
        assert_eq!(snapshot.platform_count(), 2);
    }

    #[test]
    fn test_portfolio_snapshot_totals() {
        let entries = vec![
            PlatformEntry::new(
                "Platform A",
                Decimal::from_str("10000").unwrap(),
                Decimal::from_str("12000").unwrap(),
                Currency::CZK,
            ),
            PlatformEntry::new(
                "Platform B",
                Decimal::from_str("5000").unwrap(),
                Decimal::from_str("6000").unwrap(),
                Currency::CZK,
            ),
        ];

        let snapshot =
            PortfolioSnapshot::new(NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(), entries);

        assert_eq!(
            snapshot.total_invested_in_currency(Currency::CZK).unwrap(),
            Decimal::from_str("15000").unwrap()
        );
        assert_eq!(
            snapshot.total_value_in_currency(Currency::CZK).unwrap(),
            Decimal::from_str("18000").unwrap()
        );
        assert_eq!(
            snapshot
                .total_profit_loss_in_currency(Currency::CZK)
                .unwrap(),
            Decimal::from_str("3000").unwrap()
        );
        assert_eq!(
            snapshot.total_profit_loss_percent(Currency::CZK).unwrap(),
            Decimal::from_str("20").unwrap()
        );
    }

    #[test]
    fn test_portfolio_snapshot_multi_currency() {
        let entries = vec![
            PlatformEntry::new(
                "Platform USD",
                Decimal::from_str("1000").unwrap(),
                Decimal::from_str("1200").unwrap(),
                Currency::USD,
            ),
            PlatformEntry::new(
                "Platform CZK",
                Decimal::from_str("10000").unwrap(),
                Decimal::from_str("12000").unwrap(),
                Currency::CZK,
            ),
        ];

        let rates = vec![ExchangeRate::new(
            NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(),
            Currency::USD,
            Currency::CZK,
            Decimal::from_str("23.5").unwrap(),
        )];

        let snapshot =
            PortfolioSnapshot::new(NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(), entries)
                .with_exchange_rates(rates);

        // USD platform: 1000 * 23.5 = 23500 CZK invested, 1200 * 23.5 = 28200 CZK current
        // CZK platform: 10000 CZK invested, 12000 CZK current
        // Total: 33500 CZK invested, 40200 CZK current

        assert_eq!(
            snapshot.total_invested_in_currency(Currency::CZK).unwrap(),
            Decimal::from_str("33500").unwrap()
        );
        assert_eq!(
            snapshot.total_value_in_currency(Currency::CZK).unwrap(),
            Decimal::from_str("40200").unwrap()
        );
    }

    #[test]
    fn snapshot_totals_use_inverse_and_cross_rates_when_direct_pairs_are_missing() {
        let date = NaiveDate::from_ymd_opt(2025, 12, 1).unwrap();
        let entries = [Currency::CZK, Currency::USD, Currency::EUR]
            .into_iter()
            .map(|currency| {
                PlatformEntry::new(currency.code(), Decimal::ZERO, Decimal::from(100), currency)
            })
            .collect();
        let mut snapshot = PortfolioSnapshot::new(date, entries).with_exchange_rates(vec![
            ExchangeRate::new(date, Currency::USD, Currency::CZK, Decimal::from(20)),
            ExchangeRate::new(date, Currency::EUR, Currency::CZK, Decimal::from(25)),
        ]);

        assert_eq!(
            snapshot.total_value_in_currency(Currency::CZK),
            Some(Decimal::from(4600))
        );
        assert_eq!(
            snapshot.total_value_in_currency(Currency::USD),
            Some(Decimal::from(230))
        );
        assert_eq!(
            snapshot.total_value_in_currency(Currency::EUR),
            Some(Decimal::from(184))
        );

        snapshot.exchange_rates.pop();
        assert_eq!(snapshot.total_value_in_currency(Currency::USD), None);
        assert_eq!(snapshot.total_value_in_currency(Currency::EUR), None);
    }

    #[test]
    fn test_portfolio_snapshot_serialization() {
        let entries = vec![PlatformEntry::new(
            "Test",
            Decimal::from_str("10000").unwrap(),
            Decimal::from_str("12000").unwrap(),
            Currency::CZK,
        )];

        let snapshot =
            PortfolioSnapshot::new(NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(), entries);

        let json = serde_json::to_string(&snapshot).unwrap();
        let deserialized: PortfolioSnapshot = serde_json::from_str(&json).unwrap();

        assert_eq!(snapshot, deserialized);
    }
}
