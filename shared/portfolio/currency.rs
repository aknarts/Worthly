use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Supported snapshot currencies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum Currency {
    CZK,
    USD,
    EUR,
}

impl Currency {
    /// Get the currency symbol
    pub fn symbol(&self) -> &'static str {
        match self {
            Currency::CZK => "Kč",
            Currency::USD => "$",
            Currency::EUR => "€",
        }
    }

    /// Get the currency code
    pub fn code(&self) -> &'static str {
        match self {
            Currency::CZK => "CZK",
            Currency::USD => "USD",
            Currency::EUR => "EUR",
        }
    }

    /// Parse currency from code string
    pub fn from_code(code: &str) -> Self {
        match code {
            "USD" => Currency::USD,
            "EUR" => Currency::EUR,
            "CZK" => Currency::CZK,
            _ => Currency::CZK, // Default to CZK
        }
    }

    /// Get all supported currencies
    pub fn all() -> Vec<Currency> {
        vec![Currency::CZK, Currency::USD, Currency::EUR]
    }

    /// Get the base currency for exchange rates
    /// This is the currency we use as the reference for conversions
    pub fn base_currency() -> Currency {
        Currency::EUR
    }

    /// Get target currencies that we need exchange rates for
    /// Returns currencies we want to convert from the base currency
    pub fn target_currencies() -> Vec<Currency> {
        Self::all()
            .into_iter()
            .filter(|c| c != &Self::base_currency())
            .collect()
    }

    /// Get all currency pairs we need (base -> target)
    /// Returns tuples of (from_currency, to_currency)
    pub fn required_pairs() -> Vec<(Currency, Currency)> {
        let base = Self::base_currency();
        Self::target_currencies()
            .into_iter()
            .map(|target| (base, target))
            .collect()
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.code())
    }
}

impl Default for Currency {
    fn default() -> Self {
        Currency::CZK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_currency_symbols() {
        assert_eq!(Currency::CZK.symbol(), "Kč");
        assert_eq!(Currency::USD.symbol(), "$");
        assert_eq!(Currency::EUR.symbol(), "€");
    }

    #[test]
    fn test_currency_codes() {
        assert_eq!(Currency::CZK.code(), "CZK");
        assert_eq!(Currency::USD.code(), "USD");
        assert_eq!(Currency::EUR.code(), "EUR");
    }

    #[test]
    fn test_currency_display() {
        assert_eq!(format!("{}", Currency::CZK), "CZK");
        assert_eq!(format!("{}", Currency::USD), "USD");
        assert_eq!(format!("{}", Currency::EUR), "EUR");
    }

    #[test]
    fn test_currency_default() {
        assert_eq!(Currency::default(), Currency::CZK);
    }

    #[test]
    fn test_currency_serialization() {
        let czk = Currency::CZK;
        let json = serde_json::to_string(&czk).unwrap();
        assert_eq!(json, "\"CZK\"");

        let deserialized: Currency = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, czk);
    }

    #[test]
    fn test_currency_equality() {
        assert_eq!(Currency::CZK, Currency::CZK);
        assert_ne!(Currency::CZK, Currency::USD);
    }
}
