use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CashFlowRange {
    /// Opening snapshot date in YYYY-MM-DD. Effective transactions on this date are excluded.
    pub from: String,
    /// Closing snapshot date in YYYY-MM-DD. Effective transactions on this date are included.
    pub through: String,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordCashFlows {
    /// Between 1 and 500 transactions to record together.
    pub cash_flows: Vec<CashFlowInput>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CashFlowInput {
    /// Stable source ID unique within the portfolio. Preserve it when retrying a submission.
    pub source_id: String,
    /// Platform account ID from list_platforms.
    pub account_id: String,
    /// Original transaction date in YYYY-MM-DD.
    pub date: String,
    /// When a same-day snapshot reflects this transaction. Defaults to same_day.
    #[serde(default)]
    pub snapshot_timing: SnapshotTiming,
    /// Original currency code. Use CZK, EUR, or USD.
    pub currency: String,
    /// Signed amount as an exact decimal string. Deposits are positive and withdrawals are negative.
    pub amount: String,
}

#[derive(Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotTiming {
    /// The transaction is included in a snapshot taken on the same date.
    #[default]
    SameDay,
    /// A snapshot taken on the same date excludes the transaction.
    NextDay,
    /// The source does not establish whether the same-day snapshot includes the transaction.
    Unknown,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct RecordedCashFlows {
    pub inserted: usize,
    pub already_recorded: usize,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct CashFlowRecord {
    pub source_id: String,
    pub date: String,
    /// This transaction falls on a comparison boundary with unknown same-day inclusion.
    pub uncertain_boundary: bool,
    pub platform: String,
    pub currency: String,
    pub amount: String,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct CashFlowPeriod {
    pub cash_flows: Vec<CashFlowRecord>,
    /// Platforms with cash-flow history through the closing snapshot date.
    pub tracked_platforms: Vec<String>,
}
