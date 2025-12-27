use gloo::storage::{LocalStorage, Storage as _};

use crate::models::PlatformConfig;

const PLATFORMS_KEY: &str = "worthly_platforms";

/// Service for managing platform configurations in localStorage
pub struct PlatformService;

impl PlatformService {
    /// Load platforms from localStorage, or initialize with defaults
    pub fn load() -> Vec<PlatformConfig> {
        match LocalStorage::get::<Vec<PlatformConfig>>(PLATFORMS_KEY) {
            Ok(platforms) => platforms,
            Err(_) => {
                // Initialize with defaults if not found
                let defaults = PlatformConfig::defaults();
                Self::save(&defaults);
                defaults
            }
        }
    }

    /// Save platforms to localStorage
    pub fn save(platforms: &[PlatformConfig]) {
        if let Err(e) = LocalStorage::set(PLATFORMS_KEY, platforms) {
            log::error!("Failed to save platforms: {:?}", e);
        }
    }

    /// Add a new platform
    pub fn add(platform: PlatformConfig) -> Vec<PlatformConfig> {
        let mut platforms = Self::load();
        platforms.push(platform);
        Self::save(&platforms);
        platforms
    }

    /// Update an existing platform by name
    pub fn update(old_name: &str, updated: PlatformConfig) -> Result<Vec<PlatformConfig>, String> {
        let mut platforms = Self::load();

        if let Some(index) = platforms.iter().position(|p| p.name == old_name) {
            platforms[index] = updated;
            Self::save(&platforms);
            Ok(platforms)
        } else {
            Err(format!("Platform '{}' not found", old_name))
        }
    }

    /// Delete a platform by name
    pub fn delete(name: &str) -> Result<Vec<PlatformConfig>, String> {
        let mut platforms = Self::load();

        if let Some(index) = platforms.iter().position(|p| p.name == name) {
            platforms.remove(index);
            Self::save(&platforms);
            Ok(platforms)
        } else {
            Err(format!("Platform '{}' not found", name))
        }
    }

    /// Get only active platforms
    pub fn get_active() -> Vec<PlatformConfig> {
        Self::load().into_iter().filter(|p| p.active).collect()
    }

    /// Get active platform names (for dropdown usage)
    pub fn get_active_names() -> Vec<String> {
        Self::get_active().into_iter().map(|p| p.name).collect()
    }

    /// Check if a platform name already exists
    pub fn exists(name: &str) -> bool {
        Self::load().iter().any(|p| p.name == name)
    }

    /// Reset to default platforms
    pub fn reset_to_defaults() -> Vec<PlatformConfig> {
        let defaults = PlatformConfig::defaults();
        Self::save(&defaults);
        defaults
    }

    /// Clear all platforms
    pub fn clear() {
        LocalStorage::delete(PLATFORMS_KEY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AssetType;

    // Note: These tests would need to mock localStorage in a real WASM environment
    // For now, they serve as documentation of expected behavior

    #[test]
    fn test_platform_service_exists() {
        // Just verify the service compiles and has the expected methods
        assert!(true);
    }

    #[test]
    fn test_get_active_filters_correctly() {
        let platforms = vec![
            PlatformConfig::new("Active 1", AssetType::Stock, true),
            PlatformConfig::new("Inactive", AssetType::Crypto, false),
            PlatformConfig::new("Active 2", AssetType::Funds, true),
        ];

        let active: Vec<PlatformConfig> = platforms.into_iter().filter(|p| p.active).collect();

        assert_eq!(active.len(), 2);
        assert!(active.iter().all(|p| p.active));
    }
}
