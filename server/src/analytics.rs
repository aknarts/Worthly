use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct PortfolioOverview {
    pub currency: String,
    pub history: Vec<NetWorthPoint>,
    pub latest: Option<LatestPortfolio>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct NetWorthPoint {
    pub date: String,
    pub value: Option<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct LatestPortfolio {
    pub date: String,
    pub value: Option<String>,
    pub invested: Option<String>,
    pub gain_loss: Option<String>,
    pub gain_loss_percent: Option<String>,
    pub allocation: Vec<Allocation>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct Allocation {
    pub platform: String,
    pub value: Option<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct SnapshotComparison {
    pub currency: String,
    pub from: String,
    pub through: String,
    pub opening_value: Option<String>,
    pub closing_value: Option<String>,
    pub value_change: Option<String>,
    pub value_change_percent: Option<String>,
    pub platforms: Vec<PlatformMovement>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct PlatformMovement {
    pub platform: String,
    pub opening: Option<String>,
    pub closing: Option<String>,
    /// Contribution to the change in reported net worth.
    pub contribution: Option<String>,
    pub balance_change_percent: Option<String>,
    pub fx_effect: Option<String>,
    pub net_cash_flows: Option<String>,
    pub adjusted_change: Option<String>,
    /// Change after FX and reconciled cash flows, as a percentage of opening value.
    pub adjusted_change_percent: Option<String>,
    pub coverage: Option<String>,
}
