use serde::{Deserialize, Serialize};
use std::fmt;

/// Asset type categorization
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AssetType {
    Stock,
    Crypto,
    Realestate,
    Pension,
    Funds,
    Saving,
}

impl AssetType {
    pub fn code(self) -> &'static str {
        match self {
            Self::Stock => "Stock",
            Self::Crypto => "Crypto",
            Self::Realestate => "Realestate",
            Self::Pension => "Pension",
            Self::Funds => "Funds",
            Self::Saving => "Saving",
        }
    }

    /// Get a human-readable name for the asset type
    pub fn name(&self) -> &'static str {
        match self {
            AssetType::Stock => "Stock",
            AssetType::Crypto => "Cryptocurrency",
            AssetType::Realestate => "Real Estate",
            AssetType::Pension => "Pension",
            AssetType::Funds => "Funds",
            AssetType::Saving => "Savings Account",
        }
    }
}

impl fmt::Display for AssetType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name())
    }
}

/// Platform configuration
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlatformConfig {
    pub name: String,
    pub asset_type: AssetType,
    pub active: bool,
}

impl PlatformConfig {
    /// Create a new platform configuration
    pub fn new(name: impl Into<String>, asset_type: AssetType, active: bool) -> Self {
        Self {
            name: name.into(),
            asset_type,
            active,
        }
    }

    /// Get default list of platforms from PROJECT.md
    pub fn defaults() -> Vec<Self> {
        vec![
            Self::new("Morgan&Stanley", AssetType::Stock, true),
            Self::new("Ceska Sporitelna", AssetType::Pension, true),
            Self::new("Bitstamp", AssetType::Crypto, true),
            Self::new("Conseq Horizon", AssetType::Pension, true),
            Self::new("Conseq Invest", AssetType::Funds, true),
            Self::new("Estateguru", AssetType::Realestate, true),
            Self::new("Trading 212", AssetType::Stock, true),
            Self::new("Moneta", AssetType::Saving, true),
            Self::new("Investown", AssetType::Realestate, true),
            Self::new("fio", AssetType::Stock, true),
            Self::new("Allianz", AssetType::Pension, false),
            Self::new("KB", AssetType::Funds, false),
            Self::new("Portu", AssetType::Funds, false),
            Self::new("etoro", AssetType::Stock, false),
            Self::new("Fondee", AssetType::Stock, false),
            Self::new("Fintown", AssetType::Realestate, false),
            Self::new("Etrade", AssetType::Stock, false),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_asset_type_name() {
        assert_eq!(AssetType::Stock.name(), "Stock");
        assert_eq!(AssetType::Crypto.name(), "Cryptocurrency");
        assert_eq!(AssetType::Realestate.name(), "Real Estate");
        assert_eq!(AssetType::Pension.name(), "Pension");
        assert_eq!(AssetType::Funds.name(), "Funds");
        assert_eq!(AssetType::Saving.name(), "Savings Account");
    }

    #[test]
    fn test_asset_type_display() {
        assert_eq!(format!("{}", AssetType::Stock), "Stock");
        assert_eq!(format!("{}", AssetType::Crypto), "Cryptocurrency");
    }

    #[test]
    fn test_asset_type_serialization() {
        let asset_type = AssetType::Stock;
        let json = serde_json::to_string(&asset_type).unwrap();
        assert_eq!(json, "\"Stock\"");

        let deserialized: AssetType = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, asset_type);
    }

    #[test]
    fn test_platform_config_new() {
        let platform = PlatformConfig::new("Test Platform", AssetType::Stock, true);
        assert_eq!(platform.name, "Test Platform");
        assert_eq!(platform.asset_type, AssetType::Stock);
        assert!(platform.active);
    }

    #[test]
    fn test_platform_config_serialization() {
        let platform = PlatformConfig::new("Test", AssetType::Crypto, false);
        let json = serde_json::to_string(&platform).unwrap();
        let deserialized: PlatformConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, platform);
    }

    #[test]
    fn test_platform_defaults() {
        let defaults = PlatformConfig::defaults();
        assert_eq!(defaults.len(), 17);

        // Check first platform
        assert_eq!(defaults[0].name, "Morgan&Stanley");
        assert_eq!(defaults[0].asset_type, AssetType::Stock);
        assert!(defaults[0].active);

        // Check that some platforms are inactive
        let inactive_count = defaults.iter().filter(|p| !p.active).count();
        assert_eq!(inactive_count, 7);

        // Check that active platforms are present
        assert!(defaults.iter().any(|p| p.name == "Trading 212" && p.active));
    }
}
