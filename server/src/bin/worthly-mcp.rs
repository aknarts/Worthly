use reqwest::{
    header::{HeaderMap, HeaderValue, AUTHORIZATION},
    Client, RequestBuilder,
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
    self, DateRange, Dates, Platforms, SaveStatus, Saved, SnapshotDate, Status, TOKEN_FILE_ENV,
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
        description = "Read the native balances, invested amounts, historical rates, and revision for one date. A null revision means there is no snapshot for that date.",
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
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for WorthlyMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("worthly", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "Use list_platforms to resolve account IDs and get_status before editing a date. +                 Use exact decimal strings in the account's native currency. Omit unknown amounts +                 and rates. save_status writes immediately to the explicit date. Supply the revision +                 when a snapshot exists. If it changed, reread the snapshot and reconcile before retrying.",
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
    let port: u16 = std::env::var("WORTHLY_MCP_API_PORT")
        .unwrap_or_else(|_| "8081".into())
        .parse()?;
    if port == 0 {
        return Err("WORTHLY_MCP_API_PORT must be a nonzero port".into());
    }
    let mut authorization = HeaderValue::from_str(&format!("Bearer {token}"))?;
    authorization.set_sensitive(true);
    let mut headers = HeaderMap::new();
    headers.insert(AUTHORIZATION, authorization);
    let server = WorthlyMcp {
        client: Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .default_headers(headers)
            .build()?,
        base: format!("http://127.0.0.1:{port}/agent"),
        tool_router: WorthlyMcp::tool_router(),
    };
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}
