use gloo::storage::{LocalStorage, Storage as GlooStorage};
use serde::{Deserialize, Serialize};

/// Local storage helper for persisting app data
pub struct Storage;

impl Storage {
    /// Get an item from local storage
    pub fn get<T>(key: &str) -> Option<T>
    where
        T: for<'de> Deserialize<'de>,
    {
        LocalStorage::get(key).ok()
    }

    /// Set an item in local storage
    pub fn set<T>(key: &str, value: &T) -> Result<(), String>
    where
        T: Serialize,
    {
        LocalStorage::set(key, value).map_err(|e| e.to_string())
    }

    /// Remove an item from local storage
    pub fn remove(key: &str) {
        LocalStorage::delete(key);
    }

    /// Clear all items from local storage
    pub fn clear() {
        LocalStorage::clear();
    }
}
