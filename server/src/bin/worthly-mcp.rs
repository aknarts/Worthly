use reqwest::{
    header::{HeaderMap, HeaderValue, AUTHORIZATION},
    Certificate, Client, RequestBuilder, Url,
};
use rmcp::{
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig},
    schemars::JsonSchema,
    tool, tool_handler, tool_router,
    transport::stdio,
    Json, ServerHandler, ServiceExt,
};
use serde::{de::DeserializeOwned, Deserialize};
use std::{path::Path, process::ExitCode, time::Duration};
use worthly_server::agent::{
    self, ChangePlatforms, Completed, DateRange, Dates, EarningsRecords, Platforms,
    ReplaceEarnings, ReplaceSnapshot, SaveStatus, Saved, SnapshotDate, SnapshotGuard, Status,
    TOKEN_FILE_ENV,
};

use worthly_server::{
    analytics::{PortfolioOverview, SnapshotComparison},
    cash_flows::{
        CashFlowPeriod, CashFlowRange, RecordCashFlows, RecordedCashFlows, UpdateCashFlowTiming,
        UpdatedCashFlowTiming,
    },
    dividends::{DividendPage, DividendQuery, DividendSummary, RecordDividends, RecordedDividends},
    portfolio::earnings::{EarningsEntry, EarningsRecord},
};

#[derive(Clone)]
struct WorthlyMcp {
    client: Client,
    base: String,
    tool_router: ToolRouter<Self>,
}

type ToolResult<T> = Result<Json<T>, CallToolResult>;

#[tool_router]
impl WorthlyMcp {
    #[tool(
        description = "List tracked platforms in the authorized Worthly portfolio with their account IDs, asset types, and active status.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_platforms(&self) -> ToolResult<Platforms> {
        response(self.client.get(format!("{}/platforms", self.base))).await
    }

    #[tool(
        description = "Add, update, remove, or reset tracked platform settings. Update identifies the platform by its current name. A platform with history cannot be deleted. Reset deactivates platforms outside the supplied list.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            open_world_hint = false
        )
    )]
    async fn change_platforms(
        &self,
        Parameters(request): Parameters<ChangePlatforms>,
    ) -> ToolResult<Completed> {
        response(
            self.client
                .post(format!("{}/platforms", self.base))
                .json(&request.change),
        )
        .await
    }

    #[tool(
        description = "List saved snapshot dates newest first. Filter by date or pass next_before as before to continue.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_snapshot_dates(
        &self,
        Parameters(range): Parameters<DateRange>,
    ) -> ToolResult<Dates> {
        response(
            self.client
                .get(format!("{}/snapshot-dates", self.base))
                .query(&range),
        )
        .await
    }

    #[tool(
        description = "Read native balances, saved invested amounts, invested amounts calculated from cash flows, rates, and revision for one date. A null revision means there is no snapshot for that date.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn get_status(&self, Parameters(date): Parameters<SnapshotDate>) -> ToolResult<Status> {
        response(
            self.client
                .get(format!("{}/status", self.base))
                .query(&date),
        )
        .await
    }

    #[tool(
        description = "Save supplied valuations or exchange rates directly to one current or historical snapshot. Pass the revision from get_status when updating.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn save_status(&self, Parameters(status): Parameters<SaveStatus>) -> ToolResult<Saved> {
        response(
            self.client
                .post(format!("{}/status", self.base))
                .json(&status),
        )
        .await
    }

    #[tool(
        description = "Replace a saved snapshot, optionally moving it to another date. Requires the ID and current revision from get_status. Supply the complete set of valuations and rates.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn replace_snapshot(
        &self,
        Parameters(request): Parameters<ReplaceSnapshot>,
    ) -> ToolResult<Saved> {
        response(
            self.client
                .put(format!("{}/snapshots", self.base))
                .json(&request),
        )
        .await
    }

    #[tool(
        description = "Delete one saved snapshot and its valuations and rates. Requires its ID and current revision from get_status.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn delete_snapshot(
        &self,
        Parameters(request): Parameters<SnapshotGuard>,
    ) -> ToolResult<Completed> {
        response(
            self.client
                .delete(format!("{}/snapshots", self.base))
                .json(&request),
        )
        .await
    }

    #[tool(
        description = "Read the dashboard's CZK net-worth history, latest snapshot totals, and allocation by platform.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn get_portfolio_overview(&self) -> ToolResult<PortfolioOverview> {
        response(self.client.get(format!("{}/overview", self.base))).await
    }

    #[tool(
        description = "Compare two saved snapshots using the dashboard's CZK calculation. Returns each platform’s contribution, balance change, FX effect, net cash flows, and adjusted change where the data reconciles.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn compare_snapshots(
        &self,
        Parameters(range): Parameters<CashFlowRange>,
    ) -> ToolResult<SnapshotComparison> {
        response(
            self.client
                .get(format!("{}/comparison", self.base))
                .query(&range),
        )
        .await
    }

    #[tool(
        description = "List raw dividend payments newest first. Filter by date or account and pass next_before as before to continue.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_dividends(
        &self,
        Parameters(query): Parameters<DividendQuery>,
    ) -> ToolResult<DividendPage> {
        response(
            self.client
                .get(format!("{}/dividends", self.base))
                .query(&query),
        )
        .await
    }

    #[tool(
        description = "Read the dashboard's gross dividend charts in CZK, including year and month totals, top tickers, and missing exchange-rate counts.",
        annotations(read_only_hint = true, open_world_hint = true)
    )]
    async fn get_dividend_summary(&self) -> ToolResult<DividendSummary> {
        response(self.client.get(format!("{}/dividends/summary", self.base))).await
    }

    #[tool(
        description = "Record up to 100 dividend payments in one transaction. Use stable source IDs per account. Exact retries are skipped and conflicting source IDs reject the whole batch.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn record_dividends(
        &self,
        Parameters(request): Parameters<RecordDividends>,
    ) -> ToolResult<RecordedDividends> {
        response(
            self.client
                .post(format!("{}/dividends", self.base))
                .json(&request),
        )
        .await
    }

    #[tool(
        description = "List dated cash flows for a snapshot comparison, including the saved snapshot_timing. Give the opening date as from and the closing date as through. uncertain_boundary flags flows with unclear inclusion on either snapshot date.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_cash_flows(
        &self,
        Parameters(range): Parameters<CashFlowRange>,
    ) -> ToolResult<CashFlowPeriod> {
        response(
            self.client
                .get(format!("{}/cash-flows", self.base))
                .query(&range),
        )
        .await
    }

    #[tool(
        description = "Record up to 500 cash flows atomically. Use a stable portfolio-wide source ID, positive amounts for deposits, and negative amounts for withdrawals. Exact retries are skipped. Conflicting source IDs reject the batch.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn record_cash_flows(
        &self,
        Parameters(request): Parameters<RecordCashFlows>,
    ) -> ToolResult<RecordedCashFlows> {
        response(
            self.client
                .post(format!("{}/cash-flows", self.base))
                .json(&request),
        )
        .await
    }

    #[tool(
        description = "Correct when a saved cash flow is reflected in snapshots. Get its source ID and current snapshot_timing from list_cash_flows. Use same_day when the snapshot on the transaction date includes it, next_day when it excludes it, or unknown when inclusion is unclear.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn update_cash_flow_timing(
        &self,
        Parameters(request): Parameters<UpdateCashFlowTiming>,
    ) -> ToolResult<UpdatedCashFlowTiming> {
        response(
            self.client
                .put(format!("{}/cash-flows/timing", self.base))
                .json(&request),
        )
        .await
    }

    #[tool(
        description = "List saved monthly payroll records newest first, with original currencies and the IDs and revisions needed to replace them.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_earnings(&self) -> ToolResult<EarningsRecords> {
        response(self.client.get(format!("{}/earnings", self.base))).await
    }

    #[tool(
        description = "Create a payroll record for a month and currency. Supply at least one amount as an exact decimal string. A record for the same month and currency returns a conflict.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn create_earnings(
        &self,
        Parameters(entry): Parameters<EarningsEntry>,
    ) -> ToolResult<EarningsRecord> {
        response(
            self.client
                .post(format!("{}/earnings", self.base))
                .json(&entry),
        )
        .await
    }

    #[tool(
        description = "Replace a saved payroll record. Read its current ID and revision with list_earnings. Supply the complete entry and retain every amount that should stay recorded.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn replace_earnings(
        &self,
        Parameters(request): Parameters<ReplaceEarnings>,
    ) -> ToolResult<EarningsRecord> {
        response(
            self.client
                .put(format!("{}/earnings", self.base))
                .json(&request),
        )
        .await
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for WorthlyMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("worthly", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "Use list_platforms to resolve account IDs. Use exact decimal strings and the \
                 original currencies. Before updating a snapshot with save_status, read its latest \
                 revision with get_status. Read the snapshot ID and revision with get_status before \
                 replacing or deleting a snapshot. Use record_dividends for raw dividend payments, with a \
                 stable source ID per account and both withholding fields omitted when unknown. \
                 Use record_cash_flows for input money and withdrawals, with stable source IDs \
                 unique within the portfolio.",
            )
    }
}

#[derive(Deserialize)]
struct ApiError {
    message: String,
}

async fn response<T: DeserializeOwned + serde::Serialize + JsonSchema>(
    request: RequestBuilder,
) -> ToolResult<T> {
    let response = request
        .send()
        .await
        .map_err(|_| error("Could not reach the local Worthly API."))?;
    let status = response.status();
    if !status.is_success() {
        let message = response
            .json::<ApiError>()
            .await
            .map(|body| body.message)
            .unwrap_or_else(|_| format!("The Worthly API rejected the request ({status})."));
        return Err(error(message));
    }
    response
        .json()
        .await
        .map(Json)
        .map_err(|_| error("The Worthly API returned an unexpected response."))
}

fn error(message: impl Into<String>) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(message)])
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::var_os(TOKEN_FILE_ENV)
        .ok_or("set WORTHLY_MCP_TOKEN_FILE to the path of a local agent credential")?;
    let token = agent::read_token(Path::new(&path))?;
    let mut authorization = HeaderValue::from_str(&format!("Bearer {token}"))?;
    authorization.set_sensitive(true);
    let mut headers = HeaderMap::new();
    headers.insert(AUTHORIZATION, authorization);
    let mut client = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .default_headers(headers);
    let base = match std::env::var("WORTHLY_MCP_API_ORIGIN") {
        Ok(origin) => {
            let base = https_agent_base(&origin)?;
            client = client.https_only(true).use_rustls_tls();
            if let Some(path) = std::env::var_os("WORTHLY_MCP_API_CA_FILE") {
                let certificate = Certificate::from_pem(&std::fs::read(path)?)?;
                client = client
                    .tls_built_in_root_certs(false)
                    .add_root_certificate(certificate);
            }
            base
        }
        Err(std::env::VarError::NotPresent) => {
            let port: u16 = std::env::var("WORTHLY_MCP_API_PORT")
                .unwrap_or_else(|_| "8081".into())
                .parse()?;
            if port == 0 {
                return Err("WORTHLY_MCP_API_PORT must be a nonzero port".into());
            }
            format!("http://127.0.0.1:{port}/agent")
        }
        Err(error) => return Err(error.into()),
    };
    let server = WorthlyMcp {
        client: client.build()?,
        base,
        tool_router: WorthlyMcp::tool_router(),
    };
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}

fn https_agent_base(origin: &str) -> Result<String, &'static str> {
    const ERROR: &str = "WORTHLY_MCP_API_ORIGIN must be an HTTPS origin without credentials, a path, a query, or a fragment";
    let mut url = Url::parse(origin).map_err(|_| ERROR)?;
    if url.scheme() != "https"
        || !url.has_host()
        || url.port() == Some(0)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(ERROR);
    }
    url.set_path("/agent");
    Ok(url.into())
}

#[cfg(test)]
mod tests {
    use super::https_agent_base;

    #[test]
    fn https_origins_route_to_the_agent_api() {
        assert_eq!(
            https_agent_base("https://worthly.example:8444/"),
            Ok("https://worthly.example:8444/agent".into())
        );
    }

    #[test]
    fn remote_origins_reject_cleartext_and_url_components() {
        for origin in [
            "http://worthly.example",
            "https://worthly.example:0",
            "https://name:password@worthly.example",
            "https://worthly.example/agent",
            "https://worthly.example?query=value",
            "https://worthly.example#fragment",
        ] {
            assert!(https_agent_base(origin).is_err(), "{origin}");
        }
    }
}
