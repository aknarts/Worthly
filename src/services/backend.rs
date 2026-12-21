use gloo::net::http::{Request, RequestBuilder, Response};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::models::{
    earnings::{
        ContractorAssumptions, ContractorSettings, EarningsData, EarningsEntry, EarningsRecord,
    },
    CashFlowPeriod, PlatformConfig, PortfolioSnapshot, PortfolioStore, StoredSnapshot,
};

#[derive(Clone, PartialEq, Deserialize)]
pub struct BackendPortfolio {
    pub platforms: Vec<PlatformConfig>,
    snapshots: Vec<VersionedSnapshot>,
}

#[derive(Clone, PartialEq, Deserialize)]
struct VersionedSnapshot {
    id: String,
    revision: String,
    snapshot: PortfolioSnapshot,
}

#[derive(Deserialize)]
pub struct DividendPage {
    pub dividends: Vec<DividendPayment>,
    pub next_before: Option<String>,
}

#[derive(Deserialize)]
pub struct DividendPayment {
    pub id: String,
    pub date: String,
    pub ticker: String,
    pub platform: String,
    pub amount: String,
    pub currency: String,
    pub tax: Option<String>,
    pub tax_currency: Option<String>,
}

#[derive(Serialize)]
pub struct Trading212Import {
    pub platform: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_secret: Option<String>,
    pub save_connection: bool,
    pub from: Option<String>,
    pub through: Option<String>,
    pub demo: bool,
}

#[derive(Default, Deserialize)]
pub struct Trading212Connections {
    pub storage_enabled: bool,
    pub connections: Vec<Trading212Connection>,
}

#[derive(Deserialize)]
pub struct Trading212Connection {
    pub platform: String,
    pub demo: bool,
}

#[derive(Deserialize)]
pub struct DividendImportPreview {
    pub preview_id: Option<String>,
    pub new_payments: usize,
    pub already_recorded: usize,
    pub missing_gross: usize,
    pub conflicts: usize,
    pub matches: usize,
    pub sample: Vec<DividendImportPayment>,
    pub possible_duplicates: Vec<DividendDuplicate>,
}

#[derive(Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum DividendFetchStatus {
    Fetching {
        platform: String,
        pages: usize,
        retry_in_seconds: Option<u64>,
    },
    Ready {
        platform: String,
        preview: DividendImportPreview,
    },
    Failed {
        message: String,
    },
}

#[derive(Deserialize)]
pub struct DividendImportPayment {
    pub source_id: String,
    pub date: String,
    pub ticker: String,
    pub amount: String,
    pub currency: String,
}

#[derive(Deserialize)]
pub struct DividendDuplicate {
    pub payment: DividendImportPayment,
    pub candidates: Vec<DividendImportPayment>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum DividendDuplicateDecision {
    Match { recorded_source_id: String },
    KeepSeparate,
}

#[derive(Deserialize)]
pub struct DividendImportResult {
    pub inserted: usize,
    pub needs_review: usize,
    pub conflicts: usize,
}

#[derive(Deserialize)]
pub struct DividendSummary {
    pub currency: String,
    pub periods: Vec<DividendPeriod>,
}

#[derive(Deserialize)]
pub struct DividendPeriod {
    pub year: Option<i32>,
    pub gross: Option<String>,
    pub missing_rates: usize,
    pub timeline: Vec<DividendPoint>,
    pub tickers: Vec<DividendPoint>,
}

#[derive(Clone, PartialEq, Deserialize)]
pub struct DividendPoint {
    pub label: String,
    pub amount: Option<String>,
}

#[derive(Deserialize)]
pub struct BackendError {
    pub message: String,
    #[serde(skip)]
    pub status: Option<u16>,
}

impl BackendError {
    fn unavailable() -> Self {
        Self {
            message: "The Worthly server is unavailable.".to_owned(),
            status: None,
        }
    }

    pub fn signed_out(&self) -> bool {
        self.status == Some(401)
    }
}

impl BackendPortfolio {
    pub fn snapshot_store(&self) -> PortfolioStore {
        PortfolioStore {
            snapshots: self
                .snapshots
                .iter()
                .map(|snapshot| {
                    StoredSnapshot::new_manual(snapshot.id.clone(), snapshot.snapshot.clone())
                })
                .collect(),
            ..PortfolioStore::new()
        }
    }

    pub fn revision(&self, id: &str) -> Option<String> {
        self.snapshots
            .iter()
            .find(|snapshot| snapshot.id == id)
            .map(|snapshot| snapshot.revision.clone())
    }
}

#[derive(Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum PlatformChange {
    Add {
        platform: PlatformConfig,
    },
    Update {
        name: String,
        platform: PlatformConfig,
    },
    Delete {
        name: String,
    },
    Reset {
        defaults: Vec<PlatformConfig>,
    },
}

pub enum Mutation {
    Create(PortfolioSnapshot),
    Replace {
        id: String,
        revision: String,
        snapshot: PortfolioSnapshot,
    },
    Delete {
        id: String,
        revision: String,
    },
    Platforms(PlatformChange),
}

#[derive(Serialize)]
struct Credentials {
    username: String,
    password: String,
}

#[derive(Serialize)]
struct Revision<'a> {
    revision: &'a str,
}

#[derive(Serialize)]
struct Replacement<'a> {
    revision: &'a str,
    snapshot: &'a PortfolioSnapshot,
}

pub async fn load() -> Result<BackendPortfolio, BackendError> {
    let response = Request::get("/api/portfolio")
        .send()
        .await
        .map_err(|_| BackendError::unavailable())?;
    read_json(response).await
}

pub async fn load_dividends(before: Option<&str>) -> Result<DividendPage, BackendError> {
    let mut request = Request::get("/api/dividends");
    if let Some(before) = before {
        request = request.query([("before", before)]);
    }
    let response = request
        .send()
        .await
        .map_err(|_| BackendError::unavailable())?;
    read_json(response).await
}

pub async fn preview_trading212(
    input: Trading212Import,
) -> Result<DividendFetchStatus, BackendError> {
    let response = post_request_json(
        Request::post("/api/dividends/import/trading212/preview"),
        &input,
    )
    .await?;
    read_json(response).await
}

pub async fn trading212_preview_status() -> Result<Option<DividendFetchStatus>, BackendError> {
    let response = Request::get("/api/dividends/import/trading212/preview")
        .send()
        .await
        .map_err(|_| BackendError::unavailable())?;
    read_json(response).await
}

pub async fn trading212_connections() -> Result<Trading212Connections, BackendError> {
    let response = Request::get("/api/dividends/import/trading212/connections")
        .send()
        .await
        .map_err(|_| BackendError::unavailable())?;
    read_json(response).await
}

pub async fn latest_recorded_trading212(
    platform: &str,
    demo: bool,
) -> Result<Option<String>, BackendError> {
    let response = Request::get("/api/dividends/import/trading212/latest-recorded")
        .query([
            ("platform", platform),
            ("demo", if demo { "true" } else { "false" }),
        ])
        .send()
        .await
        .map_err(|_| BackendError::unavailable())?;
    read_json(response).await
}

pub async fn forget_trading212(platform: &str, demo: bool) -> Result<(), BackendError> {
    #[derive(Serialize)]
    struct Forget<'a> {
        platform: &'a str,
        demo: bool,
    }
    send_json(
        Request::delete("/api/dividends/import/trading212/connections"),
        &Forget { platform, demo },
    )
    .await
}

pub async fn apply_trading212(
    preview_id: &str,
    decisions: &BTreeMap<String, DividendDuplicateDecision>,
) -> Result<DividendImportResult, BackendError> {
    #[derive(Serialize)]
    struct ApplyPreview<'a> {
        preview_id: &'a str,
        decisions: &'a BTreeMap<String, DividendDuplicateDecision>,
    }
    let response = post_request_json(
        Request::post("/api/dividends/import/trading212/apply"),
        &ApplyPreview {
            preview_id,
            decisions,
        },
    )
    .await?;
    read_json(response).await
}

pub async fn load_cash_flows(from: &str, through: &str) -> Result<CashFlowPeriod, BackendError> {
    let response = Request::get("/api/cash-flows")
        .query([("from", from), ("through", through)])
        .send()
        .await
        .map_err(|_| BackendError::unavailable())?;
    read_json(response).await
}

pub async fn load_dividend_summary() -> Result<DividendSummary, BackendError> {
    let response = Request::get("/api/dividends/summary")
        .send()
        .await
        .map_err(|_| BackendError::unavailable())?;
    read_json(response).await
}

pub async fn load_earnings() -> Result<EarningsData, BackendError> {
    let response = Request::get("/api/earnings")
        .send()
        .await
        .map_err(|_| BackendError::unavailable())?;
    read_json(response).await
}

pub async fn save_earnings(
    entry: &EarningsEntry,
    previous: Option<&EarningsRecord>,
) -> Result<EarningsRecord, BackendError> {
    #[derive(Serialize)]
    struct Replacement<'a> {
        revision: &'a str,
        entry: &'a EarningsEntry,
    }
    let response = if let Some(previous) = previous {
        post_request_json(
            Request::put(&format!("/api/earnings/{}", previous.id)),
            &Replacement {
                revision: &previous.revision,
                entry,
            },
        )
        .await?
    } else {
        post_request_json(Request::post("/api/earnings"), entry).await?
    };
    read_json(response).await
}

pub async fn save_contractor_settings(
    assumptions: &ContractorAssumptions,
    revision: Option<&str>,
) -> Result<ContractorSettings, BackendError> {
    #[derive(Serialize)]
    struct Update<'a> {
        revision: Option<&'a str>,
        assumptions: &'a ContractorAssumptions,
    }
    let response = post_request_json(
        Request::put("/api/earnings/settings"),
        &Update {
            revision,
            assumptions,
        },
    )
    .await?;
    read_json(response).await
}

pub async fn sign_in(username: String, password: String) -> Result<BackendPortfolio, BackendError> {
    send_json(
        Request::post("/api/session"),
        &Credentials { username, password },
    )
    .await?;
    load().await
}

pub async fn sign_out() -> Result<(), BackendError> {
    let response = Request::delete("/api/session")
        .header("X-Worthly-Request", "1")
        .send()
        .await
        .map_err(|_| BackendError::unavailable())?;
    check(response).await.map(|_| ())
}

pub async fn write(mutation: Mutation) -> Result<(), BackendError> {
    match mutation {
        Mutation::Create(snapshot) => send_json(Request::post("/api/snapshots"), &snapshot).await,
        Mutation::Replace {
            id,
            revision,
            snapshot,
        } => {
            send_json(
                Request::put(&format!("/api/snapshots/{id}")),
                &Replacement {
                    revision: &revision,
                    snapshot: &snapshot,
                },
            )
            .await
        }
        Mutation::Delete { id, revision } => {
            send_json(
                Request::delete(&format!("/api/snapshots/{id}")),
                &Revision {
                    revision: &revision,
                },
            )
            .await
        }
        Mutation::Platforms(change) => send_json(Request::post("/api/platforms"), &change).await,
    }
}

async fn send_json(request: RequestBuilder, body: &impl Serialize) -> Result<(), BackendError> {
    let response = post_request_json(request, body).await?;
    check(response).await.map(|_| ())
}

async fn post_request_json(
    request: RequestBuilder,
    body: &impl Serialize,
) -> Result<Response, BackendError> {
    request
        .header("X-Worthly-Request", "1")
        .json(body)
        .map_err(|_| BackendError::unavailable())?
        .send()
        .await
        .map_err(|_| BackendError::unavailable())
}

async fn read_json<T: DeserializeOwned>(response: Response) -> Result<T, BackendError> {
    let response = check(response).await?;
    response.json().await.map_err(|_| BackendError {
        message: "The server returned data this version of Worthly cannot read.".into(),
        status: None,
    })
}

async fn check(response: Response) -> Result<Response, BackendError> {
    if response.ok() {
        return Ok(response);
    }
    let status = response.status();
    let message = response.json::<BackendError>().await.map_or_else(
        |_| {
            if status >= 500 {
                "The Worthly server is unavailable.".to_owned()
            } else {
                "The server rejected the request.".to_owned()
            }
        },
        |error| error.message,
    );
    Err(BackendError {
        message,
        status: Some(status),
    })
}
