use chrono::{Datelike, NaiveDate};

use crate::models::{PortfolioSnapshot, PortfolioStore, StoredSnapshot};
use crate::services::storage::Storage;

const PORTFOLIO_STORE_KEY: &str = "worthly_snapshots";

/// Service for managing portfolio data in localStorage
pub struct PortfolioService;

impl PortfolioService {
    /// Load the portfolio store from localStorage
    pub fn load() -> Result<PortfolioStore, String> {
        match Storage::get::<PortfolioStore>(PORTFOLIO_STORE_KEY) {
            Some(store) => Ok(store),
            None => {
                // No existing store, create a new one
                let store = PortfolioStore::new();
                Self::save(&store)?;
                Ok(store)
            }
        }
    }

    /// Save the portfolio store to localStorage
    pub fn save(store: &PortfolioStore) -> Result<(), String> {
        Storage::set(PORTFOLIO_STORE_KEY, store)
    }

    /// Add a new snapshot to the store
    /// Note: Does not auto-save to localStorage. Call save() separately.
    pub fn add_snapshot(
        store: &mut PortfolioStore,
        snapshot: PortfolioSnapshot,
    ) -> Result<String, String> {
        // Check for duplicate date
        if store
            .snapshots
            .iter()
            .any(|s| s.snapshot.date == snapshot.date)
        {
            return Err(format!(
                "A snapshot for {} already exists",
                snapshot.date.format("%Y-%m-%d")
            ));
        }

        // Generate ID from date
        let id = Self::generate_snapshot_id(&snapshot.date);

        // Create stored snapshot
        let stored = StoredSnapshot::new_manual(id.clone(), snapshot);

        // Add to store
        store.snapshots.push(stored);
        store.mark_updated();

        // Sort by date descending (most recent first)
        store
            .snapshots
            .sort_by(|a, b| b.snapshot.date.cmp(&a.snapshot.date));

        Ok(id)
    }

    /// Update an existing snapshot
    /// Note: Does not auto-save to localStorage. Call save() separately.
    pub fn update_snapshot(
        store: &mut PortfolioStore,
        id: &str,
        snapshot: PortfolioSnapshot,
    ) -> Result<(), String> {
        // Find the index of the snapshot
        let index = store
            .snapshots
            .iter()
            .position(|s| s.id == id)
            .ok_or_else(|| format!("Snapshot with id {} not found", id))?;

        let old_date = store.snapshots[index].snapshot.date;

        // Check if date changed and conflicts with existing snapshot
        if old_date != snapshot.date {
            if store
                .snapshots
                .iter()
                .any(|s| s.id != id && s.snapshot.date == snapshot.date)
            {
                return Err(format!(
                    "A snapshot for {} already exists",
                    snapshot.date.format("%Y-%m-%d")
                ));
            }
        }

        // Update the snapshot
        store.snapshots[index].snapshot = snapshot;
        store.snapshots[index].mark_updated();
        store.mark_updated();

        // Re-sort by date
        store
            .snapshots
            .sort_by(|a, b| b.snapshot.date.cmp(&a.snapshot.date));

        Ok(())
    }

    /// Delete a snapshot by ID
    /// Note: Does not auto-save to localStorage. Call save() separately.
    pub fn delete_snapshot(store: &mut PortfolioStore, id: &str) -> Result<(), String> {
        let initial_len = store.snapshots.len();
        store.snapshots.retain(|s| s.id != id);

        if store.snapshots.len() == initial_len {
            return Err(format!("Snapshot with id {} not found", id));
        }

        store.mark_updated();

        Ok(())
    }

    /// Get a snapshot by ID
    pub fn get_snapshot<'a>(store: &'a PortfolioStore, id: &str) -> Option<&'a StoredSnapshot> {
        store.snapshots.iter().find(|s| s.id == id)
    }

    /// Get the latest snapshot (most recent date)
    pub fn get_latest_snapshot(store: &PortfolioStore) -> Option<&StoredSnapshot> {
        store.snapshots.first()
    }

    /// Get the previous snapshot (second most recent)
    pub fn get_previous_snapshot(store: &PortfolioStore) -> Option<&StoredSnapshot> {
        store.snapshots.get(1)
    }

    /// Generate a snapshot ID from a date
    fn generate_snapshot_id(date: &NaiveDate) -> String {
        format!(
            "snapshot_{}_{:02}_{:02}",
            date.year(),
            date.month(),
            date.day()
        )
    }

    /// Clear all portfolio data (for testing or reset)
    pub fn clear() {
        Storage::remove(PORTFOLIO_STORE_KEY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;
    use std::str::FromStr;

    fn create_test_snapshot(year: i32, month: u32, day: u32) -> PortfolioSnapshot {
        let date = NaiveDate::from_ymd_opt(year, month, day).unwrap();
        PortfolioSnapshot::new(date, vec![])
    }

    #[test]
    fn test_generate_snapshot_id() {
        let date = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
        let id = PortfolioService::generate_snapshot_id(&date);
        assert_eq!(id, "snapshot_2025_12_20");
    }

    #[test]
    fn test_add_snapshot() {
        let mut store = PortfolioStore::new();
        let snapshot = create_test_snapshot(2025, 12, 1);

        let result = PortfolioService::add_snapshot(&mut store, snapshot);
        assert!(result.is_ok());
        assert_eq!(store.snapshots.len(), 1);
    }

    #[test]
    fn test_add_duplicate_snapshot() {
        let mut store = PortfolioStore::new();
        let snapshot1 = create_test_snapshot(2025, 12, 1);
        let snapshot2 = create_test_snapshot(2025, 12, 1);

        let _ = PortfolioService::add_snapshot(&mut store, snapshot1);
        let result = PortfolioService::add_snapshot(&mut store, snapshot2);

        assert!(result.is_err());
        assert_eq!(store.snapshots.len(), 1);
    }

    #[test]
    fn test_update_snapshot() {
        let mut store = PortfolioStore::new();
        let snapshot = create_test_snapshot(2025, 12, 1);
        let id = PortfolioService::add_snapshot(&mut store, snapshot).unwrap();

        let updated_snapshot = create_test_snapshot(2025, 12, 1);
        let result = PortfolioService::update_snapshot(&mut store, &id, updated_snapshot);

        assert!(result.is_ok());
        assert_eq!(store.snapshots.len(), 1);
    }

    #[test]
    fn test_delete_snapshot() {
        let mut store = PortfolioStore::new();
        let snapshot = create_test_snapshot(2025, 12, 1);
        let id = PortfolioService::add_snapshot(&mut store, snapshot).unwrap();

        let result = PortfolioService::delete_snapshot(&mut store, &id);
        assert!(result.is_ok());
        assert_eq!(store.snapshots.len(), 0);
    }

    #[test]
    fn test_get_latest_snapshot() {
        let mut store = PortfolioStore::new();
        let snapshot1 = create_test_snapshot(2025, 11, 1);
        let snapshot2 = create_test_snapshot(2025, 12, 1);

        let _ = PortfolioService::add_snapshot(&mut store, snapshot1);
        let _ = PortfolioService::add_snapshot(&mut store, snapshot2);

        let latest = PortfolioService::get_latest_snapshot(&store).unwrap();
        assert_eq!(latest.snapshot.date.month(), 12);
    }

    #[test]
    fn test_snapshots_sorted_by_date() {
        let mut store = PortfolioStore::new();
        let snapshot1 = create_test_snapshot(2025, 12, 1);
        let snapshot2 = create_test_snapshot(2025, 11, 1);
        let snapshot3 = create_test_snapshot(2025, 10, 1);

        let _ = PortfolioService::add_snapshot(&mut store, snapshot2);
        let _ = PortfolioService::add_snapshot(&mut store, snapshot3);
        let _ = PortfolioService::add_snapshot(&mut store, snapshot1);

        assert_eq!(store.snapshots[0].snapshot.date.month(), 12);
        assert_eq!(store.snapshots[1].snapshot.date.month(), 11);
        assert_eq!(store.snapshots[2].snapshot.date.month(), 10);
    }
}
