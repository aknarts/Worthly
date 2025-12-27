use serde::{Deserialize, Serialize};

use super::currency::Currency;

/// User settings and preferences
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserSettings {
    /// Preferred display currency
    pub display_currency: Currency,
}

impl UserSettings {
    /// Create new user settings with defaults
    pub fn new() -> Self {
        Self {
            display_currency: Currency::CZK,
        }
    }

    /// Create settings with specific currency
    pub fn with_currency(currency: Currency) -> Self {
        Self {
            display_currency: currency,
        }
    }
}

impl Default for UserSettings {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_user_settings_default() {
        let settings = UserSettings::default();
        assert_eq!(settings.display_currency, Currency::CZK);
    }

    #[test]
    fn test_user_settings_with_currency() {
        let settings = UserSettings::with_currency(Currency::USD);
        assert_eq!(settings.display_currency, Currency::USD);
    }

    #[test]
    fn test_user_settings_serialization() {
        let settings = UserSettings::with_currency(Currency::EUR);
        let json = serde_json::to_string(&settings).unwrap();
        let deserialized: UserSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(settings, deserialized);
    }
}
