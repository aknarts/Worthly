mod deposit;
mod dividend;
mod income;
mod settings;
mod status;
mod stock;
mod store;

#[path = "../../shared/portfolio/mod.rs"]
mod portfolio;

pub use deposit::Deposit;
pub use dividend::Dividend;
pub use income::IncomeRecord;
pub use portfolio::earnings;
pub use portfolio::{
    compare_platforms, percent_change, AssetType, CashFlowPeriod, Currency, ExchangeRate,
    PlatformComparison, PlatformConfig, PlatformEntry, PortfolioSnapshot,
};
pub use settings::UserSettings;
pub use status::PlatformStatus;
pub use stock::{StockHolding, StockType};
pub use store::{DataSource, PortfolioStore, SnapshotMetadata, StoredSnapshot, SyncStatus};
