use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DividendInput {
    /// Platform account ID from list_platforms.
    pub account_id: String,
    /// Stable source identifier within this account. Use a broker transaction ID or a stable import identifier.
    pub source_id: String,
    /// Payment date in YYYY-MM-DD.
    pub date: String,
    /// Security ticker as reported by the source.
    pub ticker: String,
    /// Dividend amount before withholding, as an exact decimal string.
    pub amount: String,
    /// Three-letter payment currency code, including codes such as GBX when reported.
    pub currency: String,
    /// Withholding as an exact decimal string. Omit both tax fields if unknown. Use "0" for known zero.
    pub tax: Option<String>,
    /// Three-letter withholding currency code, which may differ from the payment currency.
    pub tax_currency: Option<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecordDividends {
    /// Between 1 and 100 payments to record together.
    pub dividends: Vec<DividendInput>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct RecordedDividends {
    pub inserted: usize,
    pub already_recorded: usize,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DividendQuery {
    /// Optional inclusive start date in YYYY-MM-DD.
    pub from: Option<String>,
    /// Optional inclusive end date in YYYY-MM-DD.
    pub through: Option<String>,
    /// Optional account ID from list_platforms.
    pub account_id: Option<String>,
    /// Optional pagination cursor returned as next_before. Keep the same filters when continuing.
    pub before: Option<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct DividendRecord {
    pub id: String,
    pub platform: String,
    #[serde(flatten)]
    pub payment: DividendInput,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct DividendPage {
    pub dividends: Vec<DividendRecord>,
    pub next_before: Option<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct DividendSummary {
    pub currency: String,
    /// First item summarizes all years. The remaining items describe individual years.
    pub periods: Vec<DividendPeriod>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct DividendPeriod {
    pub year: Option<i32>,
    pub gross: Option<String>,
    pub missing_rates: usize,
    pub timeline: Vec<DividendPoint>,
    pub tickers: Vec<DividendPoint>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct DividendPoint {
    pub label: String,
    pub amount: Option<String>,
}
