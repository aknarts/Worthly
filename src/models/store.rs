use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::snapshot::PortfolioSnapshot;

/// Main storage container for all portfolio data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortfolioStore {
    /// Schema version for future migrations
    pub version: u32,
    /// All portfolio snapshots
    pub snapshots: Vec<StoredSnapshot>,
    /// When the store was created
    pub created_at: DateTime<Utc>,
    /// Last modification time
    pub updated_at: DateTime<Utc>,
}

impl PortfolioStore {
    /// Current schema version
    pub const CURRENT_VERSION: u32 = 1;

    /// Create a new empty portfolio store
    pub fn new() -> Self {
        let now = Utc::now();
        Self {
            version: Self::CURRENT_VERSION,
            snapshots: Vec::new(),
            created_at: now,
            updated_at: now,
        }
    }

    /// Mark the store as updated
    pub fn mark_updated(&mut self) {
        self.updated_at = Utc::now();
    }
}

impl Default for PortfolioStore {
    fn default() -> Self {
        Self::new()
    }
}

/// A portfolio snapshot with metadata
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredSnapshot {
    /// Unique identifier for this snapshot
    pub id: String,
    /// The actual portfolio snapshot data
    pub snapshot: PortfolioSnapshot,
    /// Metadata for sync and auditing
    pub metadata: SnapshotMetadata,
}

impl StoredSnapshot {
    /// Create a new stored snapshot with manual data source
    pub fn new_manual(id: String, snapshot: PortfolioSnapshot) -> Self {
        let now = Utc::now();
        Self {
            id,
            snapshot,
            metadata: SnapshotMetadata {
                created_at: now,
                updated_at: now,
                source: DataSource::Manual,
                sync_status: SyncStatus::Local,
            },
        }
    }

    /// Mark this snapshot as updated
    pub fn mark_updated(&mut self) {
        self.metadata.updated_at = Utc::now();
    }
}

/// Metadata about a snapshot for sync and auditing
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnapshotMetadata {
    /// When this snapshot was created
    pub created_at: DateTime<Utc>,
    /// When this snapshot was last updated
    pub updated_at: DateTime<Utc>,
    /// Where the data originated
    pub source: DataSource,
    /// Sync status with upstream
    pub sync_status: SyncStatus,
}

/// The source of a snapshot's data
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum DataSource {
    /// Manually entered by user locally
    Manual,
    /// Synced from Google Sheets
    GoogleSheets {
        /// Row ID in the spreadsheet
        row_id: String,
    },
}

/// Sync status with upstream data source
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status")]
pub enum SyncStatus {
    /// Only exists locally, not synced
    Local,
    /// Synced with upstream
    Synced {
        /// When it was last synced
        at: DateTime<Utc>,
    },
    /// Local changes pending upload
    PendingUpload,
    /// Conflict with upstream data
    Conflict {
        /// When upstream was last modified
        upstream_at: DateTime<Utc>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use rust_decimal::Decimal;
    use std::str::FromStr;

    #[test]
    fn test_portfolio_store_new() {
        let store = PortfolioStore::new();
        assert_eq!(store.version, PortfolioStore::CURRENT_VERSION);
        assert_eq!(store.snapshots.len(), 0);
    }

    #[test]
    fn test_portfolio_store_serialization() {
        let store = PortfolioStore::new();
        let json = serde_json::to_string(&store).unwrap();
        let deserialized: PortfolioStore = serde_json::from_str(&json).unwrap();
        assert_eq!(store.version, deserialized.version);
    }

    #[test]
    fn test_stored_snapshot_new_manual() {
        let snapshot =
            PortfolioSnapshot::new(NaiveDate::from_ymd_opt(2025, 12, 1).unwrap(), vec![]);
        let stored = StoredSnapshot::new_manual("test-id".to_string(), snapshot);
        assert_eq!(stored.id, "test-id");
        assert_eq!(stored.metadata.source, DataSource::Manual);
        assert_eq!(stored.metadata.sync_status, SyncStatus::Local);
    }

    #[test]
    fn test_data_source_serialization() {
        let manual = DataSource::Manual;
        let json = serde_json::to_string(&manual).unwrap();
        let deserialized: DataSource = serde_json::from_str(&json).unwrap();
        assert_eq!(manual, deserialized);

        let sheets = DataSource::GoogleSheets {
            row_id: "123".to_string(),
        };
        let json = serde_json::to_string(&sheets).unwrap();
        let deserialized: DataSource = serde_json::from_str(&json).unwrap();
        assert_eq!(sheets, deserialized);
    }

    #[test]
    fn test_sync_status_serialization() {
        let local = SyncStatus::Local;
        let json = serde_json::to_string(&local).unwrap();
        let deserialized: SyncStatus = serde_json::from_str(&json).unwrap();
        assert_eq!(local, deserialized);

        let pending = SyncStatus::PendingUpload;
        let json = serde_json::to_string(&pending).unwrap();
        let deserialized: SyncStatus = serde_json::from_str(&json).unwrap();
        assert_eq!(pending, deserialized);
    }
}
