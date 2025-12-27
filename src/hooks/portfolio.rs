use chrono::NaiveDate;
use yew::prelude::*;

use crate::models::{PortfolioSnapshot, PortfolioStore, StoredSnapshot};
use crate::services::PortfolioService;

/// Hook to manage portfolio state with localStorage persistence
#[hook]
pub fn use_portfolio() -> UsePortfolioHandle {
    let store = use_state(|| PortfolioService::load().unwrap_or_else(|_| PortfolioStore::new()));
    let loading = use_state(|| false);
    let error = use_state(|| None::<String>);

    // Create handle with actions
    let handle = UsePortfolioHandle {
        store: (*store).clone(),
        loading: *loading,
        error: (*error).clone(),
        add_snapshot: {
            let store = store.clone();
            let error = error.clone();
            Callback::from(move |snapshot: PortfolioSnapshot| {
                let mut store_data = (*store).clone();
                match PortfolioService::add_snapshot(&mut store_data, snapshot) {
                    Ok(_) => {
                        if let Err(e) = PortfolioService::save(&store_data) {
                            error.set(Some(format!("Failed to save: {}", e)));
                        } else {
                            store.set(store_data);
                            error.set(None);
                        }
                    }
                    Err(e) => {
                        error.set(Some(e));
                    }
                }
            })
        },
        update_snapshot: {
            let store = store.clone();
            let error = error.clone();
            Callback::from(move |(id, snapshot): (String, PortfolioSnapshot)| {
                let mut store_data = (*store).clone();
                match PortfolioService::update_snapshot(&mut store_data, &id, snapshot) {
                    Ok(_) => {
                        if let Err(e) = PortfolioService::save(&store_data) {
                            error.set(Some(format!("Failed to save: {}", e)));
                        } else {
                            store.set(store_data);
                            error.set(None);
                        }
                    }
                    Err(e) => {
                        error.set(Some(e));
                    }
                }
            })
        },
        delete_snapshot: {
            let store = store.clone();
            let error = error.clone();
            Callback::from(move |id: String| {
                let mut store_data = (*store).clone();
                match PortfolioService::delete_snapshot(&mut store_data, &id) {
                    Ok(_) => {
                        if let Err(e) = PortfolioService::save(&store_data) {
                            error.set(Some(format!("Failed to save: {}", e)));
                        } else {
                            store.set(store_data);
                            error.set(None);
                        }
                    }
                    Err(e) => {
                        error.set(Some(e));
                    }
                }
            })
        },
    };

    handle
}

/// Handle for interacting with portfolio data
#[derive(Clone)]
pub struct UsePortfolioHandle {
    pub store: PortfolioStore,
    pub loading: bool,
    pub error: Option<String>,
    pub add_snapshot: Callback<PortfolioSnapshot>,
    pub update_snapshot: Callback<(String, PortfolioSnapshot)>,
    pub delete_snapshot: Callback<String>,
}

impl PartialEq for UsePortfolioHandle {
    fn eq(&self, other: &Self) -> bool {
        // Compare only the data fields, not callbacks
        self.store == other.store && self.loading == other.loading && self.error == other.error
    }
}

impl UsePortfolioHandle {
    /// Get all snapshots sorted by date (newest first)
    pub fn snapshots(&self) -> Vec<&StoredSnapshot> {
        let mut snapshots: Vec<&StoredSnapshot> = self.store.snapshots.iter().collect();
        snapshots.sort_by(|a, b| b.snapshot.date.cmp(&a.snapshot.date));
        snapshots
    }

    /// Get snapshot by ID
    pub fn get_snapshot(&self, id: &str) -> Option<&StoredSnapshot> {
        PortfolioService::get_snapshot(&self.store, id)
    }

    /// Get latest snapshot
    pub fn latest_snapshot(&self) -> Option<&StoredSnapshot> {
        PortfolioService::get_latest_snapshot(&self.store)
    }

    /// Get snapshot by date
    pub fn get_snapshot_by_date(&self, date: NaiveDate) -> Option<&StoredSnapshot> {
        self.store
            .snapshots
            .iter()
            .find(|s| s.snapshot.date == date)
    }

    /// Check if a snapshot exists for a given date
    pub fn has_snapshot_for_date(&self, date: NaiveDate) -> bool {
        self.get_snapshot_by_date(date).is_some()
    }

    /// Get total count of snapshots
    pub fn count(&self) -> usize {
        self.store.snapshots.len()
    }

    /// Check if store is empty
    pub fn is_empty(&self) -> bool {
        self.store.snapshots.is_empty()
    }
}
