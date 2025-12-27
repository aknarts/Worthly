use yew::prelude::*;

use crate::models::{AssetType, PlatformConfig};
use crate::services::PlatformService;

/// Hook for managing platforms
#[hook]
pub fn use_platforms() -> UsePlatformsHandle {
    let platforms = use_state(|| PlatformService::load());
    let error = use_state(|| None::<String>);

    // Load platforms on first render
    {
        let platforms = platforms.clone();
        use_effect_with((), move |_| {
            platforms.set(PlatformService::load());
            || ()
        });
    }

    let add_platform = {
        let platforms = platforms.clone();
        let error = error.clone();

        Callback::from(move |platform: PlatformConfig| {
            error.set(None);

            // Check if platform name already exists
            if PlatformService::exists(&platform.name) {
                error.set(Some(format!("Platform '{}' already exists", platform.name)));
                return;
            }

            let updated = PlatformService::add(platform);
            platforms.set(updated);
        })
    };

    let update_platform = {
        let platforms = platforms.clone();
        let error = error.clone();

        Callback::from(move |(old_name, updated): (String, PlatformConfig)| {
            error.set(None);

            // Check if the new name already exists (and it's not the same platform)
            if old_name != updated.name && PlatformService::exists(&updated.name) {
                error.set(Some(format!("Platform '{}' already exists", updated.name)));
                return;
            }

            match PlatformService::update(&old_name, updated) {
                Ok(updated_platforms) => {
                    platforms.set(updated_platforms);
                }
                Err(e) => {
                    error.set(Some(e));
                }
            }
        })
    };

    let delete_platform = {
        let platforms = platforms.clone();
        let error = error.clone();

        Callback::from(move |name: String| {
            error.set(None);

            match PlatformService::delete(&name) {
                Ok(updated_platforms) => {
                    platforms.set(updated_platforms);
                }
                Err(e) => {
                    error.set(Some(e));
                }
            }
        })
    };

    let reset_to_defaults = {
        let platforms = platforms.clone();
        let error = error.clone();

        Callback::from(move |_| {
            error.set(None);
            let defaults = PlatformService::reset_to_defaults();
            platforms.set(defaults);
        })
    };

    let clear_error = {
        let error = error.clone();
        Callback::from(move |_| {
            error.set(None);
        })
    };

    UsePlatformsHandle {
        platforms: (*platforms).clone(),
        active_platforms: PlatformService::get_active(),
        active_platform_names: PlatformService::get_active_names(),
        error: (*error).clone(),
        add_platform,
        update_platform,
        delete_platform,
        reset_to_defaults,
        clear_error,
    }
}

/// Handle returned by use_platforms hook
#[derive(Clone, PartialEq)]
pub struct UsePlatformsHandle {
    /// All platforms (active and inactive)
    pub platforms: Vec<PlatformConfig>,
    /// Only active platforms
    pub active_platforms: Vec<PlatformConfig>,
    /// Active platform names (for dropdowns)
    pub active_platform_names: Vec<String>,
    /// Error message if any
    pub error: Option<String>,
    /// Add a new platform
    pub add_platform: Callback<PlatformConfig>,
    /// Update an existing platform (old_name, new_platform)
    pub update_platform: Callback<(String, PlatformConfig)>,
    /// Delete a platform by name
    pub delete_platform: Callback<String>,
    /// Reset platforms to defaults
    pub reset_to_defaults: Callback<()>,
    /// Clear error message
    pub clear_error: Callback<()>,
}
