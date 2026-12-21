use chrono::NaiveDate;
use yew::prelude::*;

use crate::components::context::backend_context::{BackendContext, Completion};
use crate::models::{PortfolioSnapshot, PortfolioStore, StoredSnapshot};
use crate::services::{backend::Mutation, PortfolioService};

pub enum SnapshotChange {
    Add(PortfolioSnapshot),
    Update(String, PortfolioSnapshot),
    Delete(String),
}

#[hook]
pub fn use_portfolio() -> UsePortfolioHandle {
    let backend = use_context::<BackendContext>();
    let local_store = use_state(|| {
        if backend.is_some() {
            PortfolioStore::new()
        } else {
            PortfolioService::load().unwrap_or_default()
        }
    });
    let store = use_memo(
        backend.as_ref().map(|backend| backend.portfolio.clone()),
        |data| data.as_ref().map(|portfolio| portfolio.snapshot_store()),
    );
    let error = use_state(|| None::<String>);

    let change = {
        let local_store = local_store.clone();
        let error = error.clone();
        let backend = backend.clone();
        Callback::from(move |(change, complete): (SnapshotChange, Completion)| {
            let error = error.clone();
            let finish = Callback::from(move |result: Result<(), String>| {
                error.set(result.as_ref().err().cloned());
                complete.emit(result);
            });

            if let Some(backend) = &backend {
                match remote_change(backend, change) {
                    Ok(mutation) => backend.mutate.emit((mutation, finish)),
                    Err(error) => finish.emit(Err(error)),
                }
            } else {
                let mut next = (*local_store).clone();
                let result = match change {
                    SnapshotChange::Add(snapshot) => {
                        PortfolioService::add_snapshot(&mut next, snapshot).map(|_| ())
                    }
                    SnapshotChange::Update(id, snapshot) => {
                        PortfolioService::update_snapshot(&mut next, &id, snapshot)
                    }
                    SnapshotChange::Delete(id) => PortfolioService::delete_snapshot(&mut next, &id),
                }
                .and_then(|_| PortfolioService::save(&next));
                if result.is_ok() {
                    local_store.set(next);
                }
                finish.emit(result);
            }
        })
    };

    UsePortfolioHandle {
        store: (*store).clone().unwrap_or_else(|| (*local_store).clone()),
        connected_mode: backend.is_some(),
        error: (*error).clone(),
        change,
    }
}

fn remote_change(backend: &BackendContext, change: SnapshotChange) -> Result<Mutation, String> {
    let revision = |id: &str| {
        backend
            .portfolio
            .revision(id)
            .ok_or_else(|| "Snapshot not found.".to_owned())
    };
    match change {
        SnapshotChange::Add(snapshot) => Ok(Mutation::Create(snapshot)),
        SnapshotChange::Update(id, snapshot) => Ok(Mutation::Replace {
            revision: revision(&id)?,
            id,
            snapshot,
        }),
        SnapshotChange::Delete(id) => Ok(Mutation::Delete {
            revision: revision(&id)?,
            id,
        }),
    }
}

#[derive(Clone, PartialEq)]
pub struct UsePortfolioHandle {
    pub store: PortfolioStore,
    pub connected_mode: bool,
    pub error: Option<String>,
    pub change: Callback<(SnapshotChange, Completion)>,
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
