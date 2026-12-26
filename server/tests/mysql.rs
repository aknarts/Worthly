use axum::{
    body::{to_bytes, Body},
    http::{header, HeaderValue, Method, Request, StatusCode},
    Router,
};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::migrate::MigrateError;
use sqlx::mysql::MySqlConnectOptions;
use sqlx::{Connection, MySql, MySqlConnection, MySqlPool, Transaction};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout, Command},
};
use tower::ServiceExt;
use worthly_server::snapshots::{
    Currency, ExchangeRate, SnapshotData, SnapshotError, Snapshots, Valuation,
};
use worthly_server::{agent, api};
use worthly_server::{database_options, MIGRATOR};

fn test_options(file_variable: &str, database: &str) -> MySqlConnectOptions {
    let path = std::env::var_os(file_variable).expect("set the test credentials file path");
    let options = database_options(Path::new(&path)).unwrap();
    assert_eq!(options.get_database(), Some(database));
    options
}

async fn pool(file_variable: &str, database: &str) -> MySqlPool {
    MySqlPool::connect_with(test_options(file_variable, database))
        .await
        .unwrap()
}

struct McpClient {
    child: Child,
    input: ChildStdin,
    output: Lines<BufReader<ChildStdout>>,
    id: u64,
}

impl McpClient {
    async fn start(port: u16, token: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_worthly-mcp"))
            .env(agent::TOKEN_FILE_ENV, token)
            .env("WORTHLY_MCP_API_PORT", port.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut client = Self {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()).lines(),
            child,
            id: 0,
        };
        let initialized = client
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2025-11-25", "capabilities": {},
                    "clientInfo": {"name": "worthly-test", "version": "0.1.0"}
                }),
            )
            .await;
        assert_eq!(initialized["serverInfo"]["name"], "worthly");
        client
            .send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            .await;
        client
    }

    async fn send(&mut self, message: Value) {
        self.input
            .write_all(message.to_string().as_bytes())
            .await
            .unwrap();
        self.input.write_all(b"\n").await.unwrap();
        self.input.flush().await.unwrap();
    }

    async fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        self.send(json!({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params}))
            .await;
        let result = tokio::time::timeout(Duration::from_secs(10), self.output.next_line())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let response: Value = serde_json::from_str(&result).unwrap();
        assert_eq!(response["id"], self.id);
        assert!(response.get("error").is_none(), "{response}");
        response["result"].clone()
    }

    async fn tool(&mut self, name: &str, arguments: Value) -> Value {
        let result = self
            .request("tools/call", json!({"name": name, "arguments": arguments}))
            .await;
        assert_ne!(result["isError"], true, "{result}");
        result["structuredContent"].clone()
    }

    async fn assert_tool_error(&mut self, name: &str, arguments: Value, message: &str) {
        let result = self
            .request("tools/call", json!({"name": name, "arguments": arguments}))
            .await;
        assert_eq!(result["isError"], true, "{result}");
        assert!(
            result["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains(message),
            "{result}"
        );
    }

    async fn stop(mut self) {
        drop(self.input);
        let status = tokio::time::timeout(Duration::from_secs(5), self.child.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(status.success());
    }
}

#[tokio::test]
#[ignore = "requires a disposable, freshly migrated MySQL 8.4 worthly_mcp_test database"]
async fn mcp_can_fill_current_and_historical_status_and_enforces_credential_scope() {
    let admin = pool("WORTHLY_TEST_MCP_ADMIN_URL_FILE", "worthly_mcp_test").await;
    let app = pool("WORTHLY_TEST_MCP_APP_URL_FILE", "worthly_mcp_test").await;
    let mut tx = admin.begin().await.unwrap();
    let (_, portfolio, account) = seed_portfolio(&mut tx, "synthetic-mcp-owner").await;
    let (_, other, other_account) = seed_portfolio(&mut tx, "synthetic-mcp-other").await;
    tx.commit().await.unwrap();
    let mut suffix = [0; 8];
    getrandom::fill(&mut suffix).unwrap();
    let temp = std::env::temp_dir().join(format!("worthly-mcp-{}", hex::encode(suffix)));
    std::fs::create_dir(&temp).unwrap();
    let write = temp.join("write");
    let read = temp.join("read");
    let other_token = temp.join("other");
    let issued = agent::issue(
        &admin,
        "synthetic-mcp-owner",
        portfolio,
        "writer",
        true,
        &write,
    )
    .await
    .unwrap();
    let read_id = agent::issue(
        &admin,
        "synthetic-mcp-owner",
        portfolio,
        "reader",
        false,
        &read,
    )
    .await
    .unwrap();
    agent::issue(
        &admin,
        "synthetic-mcp-other",
        other,
        "writer",
        true,
        &other_token,
    )
    .await
    .unwrap();
    assert!(agent::issue(
        &admin,
        "synthetic-mcp-other",
        portfolio,
        "invalid",
        true,
        &temp.join("invalid")
    )
    .await
    .is_err());

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = api::router(
        api::AppState::new(app, HeaderValue::from_static("http://127.0.0.1:8080")).unwrap(),
    );
    let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let mut writer = McpClient::start(port, &write).await;
    let mut reader = McpClient::start(port, &read).await;
    let mut other_client = McpClient::start(port, &other_token).await;
    let flow = |id: &str, account: u64, date: &str, timing: &str, amount: &str| {
        json!({
            "source_id": id, "account_id": account.to_string(), "date": date,
            "snapshot_timing": timing, "currency": "USD", "amount": amount
        })
    };
    let batch = json!({"cash_flows": [
        flow("start", account, "2024-01-01", "same_day", "25"),
        flow("deferred", account, "2024-01-01", "next_day", "25.125"),
        flow("end", account, "2024-01-31", "same_day", "-5"),
        flow("uncertain", account, "2024-01-31", "unknown", "1")
    ]});
    reader
        .assert_tool_error("record_cash_flows", batch.clone(), "read access only")
        .await;
    assert_eq!(
        writer.tool("record_cash_flows", batch.clone()).await,
        json!({"inserted": 4, "already_recorded": 0})
    );
    assert_eq!(
        writer.tool("record_cash_flows", batch).await,
        json!({"inserted": 0, "already_recorded": 4})
    );
    writer
        .assert_tool_error(
            "record_cash_flows",
            json!({"cash_flows": [
                flow("before-conflict", account, "2024-01-25", "same_day", "1"),
                flow("deferred", account, "2024-01-01", "same_day", "25.125")
            ]}),
            "different details",
        )
        .await;
    writer
        .assert_tool_error(
            "record_cash_flows",
            json!({"cash_flows": [
                flow("foreign", other_account, "2024-01-15", "same_day", "1")
            ]}),
            "in this portfolio",
        )
        .await;
    let range = json!({"from": "2024-01-01", "through": "2024-01-31"});
    let response = reader.tool("list_cash_flows", range.clone()).await;
    let flows = response["cash_flows"].as_array().unwrap();
    assert_eq!(flows.len(), 3);
    assert_eq!(flows[0]["amount"], "-5");
    assert_eq!(flows[0]["snapshot_timing"], "same_day");
    assert_eq!(flows[1]["uncertain_boundary"], true);
    assert_eq!(flows[1]["snapshot_timing"], "unknown");
    assert_eq!(flows[2]["source_id"], "deferred");
    assert_eq!(flows[2]["date"], "2024-01-01");
    assert_eq!(flows[2]["amount"], "25.125");
    assert_eq!(flows[2]["snapshot_timing"], "next_day");
    assert_eq!(
        other_client.tool("list_cash_flows", range.clone()).await["cash_flows"],
        json!([])
    );
    let update = json!({
        "source_id": "deferred", "expected_snapshot_timing": "next_day", "snapshot_timing": "same_day"
    });
    reader
        .assert_tool_error(
            "update_cash_flow_timing",
            update.clone(),
            "read access only",
        )
        .await;
    other_client
        .assert_tool_error("update_cash_flow_timing", update.clone(), "not found")
        .await;
    assert_eq!(
        writer.tool("update_cash_flow_timing", update).await["changed"],
        true
    );
    let response = reader.tool("list_cash_flows", range).await;
    assert_eq!(response["cash_flows"], json!([flows[0], flows[1]]));
    let large_batch = (0..500)
        .map(|row| {
            flow(
                &format!("batch-{row:03}-{}", "x".repeat(170)),
                account,
                "2099-01-01",
                "same_day",
                "1",
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        writer
            .tool("record_cash_flows", json!({"cash_flows": large_batch}))
            .await["inserted"],
        500
    );

    let tools = writer.request("tools/list", json!({})).await;
    for name in [
        "list_cash_flows",
        "record_cash_flows",
        "update_cash_flow_timing",
        "change_platforms",
        "replace_snapshot",
        "delete_snapshot",
        "get_portfolio_overview",
        "compare_snapshots",
        "get_dividend_summary",
    ] {
        assert!(
            tools["tools"]
                .as_array()
                .unwrap()
                .iter()
                .any(|tool| tool["name"] == name),
            "{name}"
        );
    }
    assert_eq!(
        writer.tool("list_platforms", json!({})).await["platforms"][0]["account_id"],
        account.to_string()
    );
    assert_eq!(
        other_client.tool("list_platforms", json!({})).await["platforms"][0]["account_id"],
        other_account.to_string()
    );

    let historical = "2024-01-31";
    let today = sqlx::query_scalar::<_, NaiveDate>("SELECT UTC_DATE()")
        .fetch_one(&admin)
        .await
        .unwrap()
        .to_string();
    let saved = writer.tool("save_status", json!({
        "date": historical,
        "valuations": [{"account_id": account.to_string(), "currency": "USD", "balance": "101.25", "invested_amount": "94.125"}],
        "exchange_rates": [{"date": "2024-01-30", "from_currency": "USD", "to_currency": "CZK", "rate": "22.93"}],
    })).await;
    assert_eq!(saved["revision"], "1");
    let created_today = writer.tool("save_status", json!({
        "date": today,
        "valuations": [{"account_id": account.to_string(), "currency": "CZK", "balance": "123.4567890123456789012345678"}],
    })).await;
    assert_eq!(created_today["revision"], "1");
    let current = reader.tool("get_status", json!({"date": today})).await;
    assert_eq!(
        current["valuations"][0]["balance"],
        "123.4567890123456789012345678"
    );
    assert!(current["valuations"][0]["invested_amount"].is_null());

    let patch = json!({
        "date": historical, "expected_revision": "1",
        "valuations": [{"account_id": account.to_string(), "currency": "USD", "balance": "112.75"}],
    });
    assert_eq!(
        writer.tool("save_status", patch.clone()).await["revision"],
        "2"
    );
    assert_eq!(
        writer.tool("save_status", patch.clone()).await["changed"],
        false
    );
    let mut stale = patch.clone();
    stale["valuations"][0]["balance"] = json!("118");
    writer
        .assert_tool_error("save_status", stale, "changed")
        .await;
    reader
        .assert_tool_error("save_status", patch, "read access only")
        .await;

    let history = writer.tool("get_status", json!({"date": historical})).await;
    assert_eq!(history["valuations"][0]["invested_amount"], "94.125");
    assert_eq!(history["exchange_rates"][0]["date"], "2024-01-30");
    assert_eq!(history["exchange_rates"][0]["rate"], "22.93");
    assert_eq!(
        reader
            .tool("list_snapshot_dates", json!({"through": historical}))
            .await["dates"],
        json!([historical])
    );
    assert!(other_client
        .tool("get_status", json!({"date": historical}))
        .await["revision"]
        .is_null());
    other_client
        .assert_tool_error(
            "save_status",
            json!({
                "date": historical,
                "valuations": [
                    {"account_id": other_account.to_string(), "currency": "USD", "balance": "100"},
                    {"account_id": account.to_string(), "currency": "USD", "balance": "100"},
                ],
            }),
            "not in this portfolio",
        )
        .await;
    assert!(other_client
        .tool("get_status", json!({"date": historical}))
        .await["revision"]
        .is_null());

    verify_dividend_ledger(
        &mut writer,
        &mut reader,
        &mut other_client,
        account,
        other_account,
    )
    .await;

    verify_portfolio_parity(&mut writer, &mut reader, &mut other_client, account).await;
    verify_earnings_tools(&mut writer, &mut reader, &mut other_client).await;

    assert!(agent::revoke(&admin, "synthetic-mcp-owner", issued)
        .await
        .unwrap());
    writer
        .assert_tool_error("get_status", json!({"date": historical}), "revoked")
        .await;
    sqlx::query("UPDATE agent_credentials SET expires_at = UTC_TIMESTAMP() WHERE id = ?")
        .bind(read_id)
        .execute(&admin)
        .await
        .unwrap();
    reader
        .assert_tool_error("get_status", json!({"date": historical}), "expired")
        .await;
    writer.stop().await;
    reader.stop().await;
    other_client.stop().await;
    task.abort();
    std::fs::remove_dir_all(&temp).unwrap();
}

async fn verify_earnings_tools(
    writer: &mut McpClient,
    reader: &mut McpClient,
    other: &mut McpClient,
) {
    let entry = json!({
        "period": "2025-01-01",
        "currency": "CZK",
        "amounts": {"gross_pay": "100.25", "employee_pension": "0"}
    });
    reader
        .assert_tool_error("create_earnings", entry.clone(), "read access only")
        .await;
    let created = writer.tool("create_earnings", entry.clone()).await;
    assert_eq!(created["revision"], "1");
    assert_eq!(created["entry"]["amounts"]["gross_pay"], "100.25");
    assert_eq!(created["entry"]["amounts"]["employee_pension"], "0");
    assert!(created["entry"]["amounts"]["net_pay"].is_null());
    writer
        .assert_tool_error("create_earnings", entry, "already exists")
        .await;
    assert_eq!(
        reader.tool("list_earnings", json!({})).await["records"],
        json!([created])
    );
    assert_eq!(
        other.tool("list_earnings", json!({})).await["records"],
        json!([])
    );

    let replacement = json!({
        "id": created["id"],
        "revision": created["revision"],
        "entry": {
            "period": "2025-01-01", "currency": "CZK",
            "amounts": {"gross_pay": "105.50"}
        }
    });
    reader
        .assert_tool_error("replace_earnings", replacement.clone(), "read access only")
        .await;
    other
        .assert_tool_error("replace_earnings", replacement.clone(), "unavailable")
        .await;
    let updated = writer.tool("replace_earnings", replacement.clone()).await;
    assert_eq!(updated["id"], created["id"]);
    assert_eq!(updated["revision"], "2");
    assert_eq!(updated["entry"]["amounts"]["gross_pay"], "105.50");
    assert!(updated["entry"]["amounts"]["employee_pension"].is_null());
    writer
        .assert_tool_error("replace_earnings", replacement, "changed")
        .await;
    assert_eq!(
        reader.tool("list_earnings", json!({})).await["records"],
        json!([updated])
    );
}

async fn verify_portfolio_parity(
    writer: &mut McpClient,
    reader: &mut McpClient,
    other: &mut McpClient,
    account: u64,
) {
    let spare = json!({"name": "Synthetic spare", "asset_type": "Saving", "active": true});
    let add = json!({"change": {"action": "add", "platform": spare}});
    reader
        .assert_tool_error("change_platforms", add.clone(), "read access only")
        .await;
    assert_eq!(writer.tool("change_platforms", add).await["success"], true);
    let renamed = json!({"name": "Synthetic unused", "asset_type": "Funds", "active": true});
    writer
        .tool(
            "change_platforms",
            json!({"change": {
                "action": "update", "name": "Synthetic spare", "platform": renamed
            }}),
        )
        .await;
    writer
        .tool(
            "change_platforms",
            json!({"change": {"action": "reset", "defaults": [
                {"name": "Synthetic account", "asset_type": "Stock", "active": true}
            ]}}),
        )
        .await;
    let platforms = reader.tool("list_platforms", json!({})).await;
    assert!(platforms["platforms"]
        .as_array()
        .unwrap()
        .iter()
        .any(|platform| platform["name"] == "Synthetic unused" && platform["active"] == false));
    writer
        .tool(
            "change_platforms",
            json!({"change": {
                "action": "delete", "name": "Synthetic unused"
            }}),
        )
        .await;
    writer
        .assert_tool_error(
            "change_platforms",
            json!({"change": {
                "action": "delete", "name": "Synthetic account"
            }}),
            "history",
        )
        .await;

    let opening = "2024-02-01";
    let closing = "2024-03-01";
    for (date, value, invested, rate) in
        [(opening, "100", "80", "20"), (closing, "125", "80", "25")]
    {
        writer.tool("save_status", json!({
            "date": date,
            "valuations": [{"account_id": account.to_string(), "currency": "USD",
                            "balance": value, "invested_amount": invested}],
            "exchange_rates": [{"date": date, "from_currency": "USD", "to_currency": "CZK", "rate": rate}]
        })).await;
    }
    writer
        .tool(
            "record_cash_flows",
            json!({"cash_flows": [{
                "source_id": "comparison-testing", "account_id": account.to_string(),
                "date": closing, "currency": "USD", "amount": "20", "snapshot_timing": "unknown"
            }]}),
        )
        .await;

    let range = json!({"from": opening, "through": closing});
    let comparison = reader.tool("compare_snapshots", range.clone()).await;
    let row = &comparison["platforms"][0];
    assert!(row["net_cash_flows"].is_null());
    assert!(row["adjusted_change"].is_null());
    let unresolved = reader.tool("get_status", json!({"date": closing})).await;
    assert_eq!(unresolved["valuations"][0]["invested_amount"], "80");
    assert_eq!(
        unresolved["invested_from_cash_flows"],
        json!([{"account_id": account.to_string(), "currency": "USD", "amount": null}])
    );

    let update = json!({
        "source_id": "comparison-testing",
        "expected_snapshot_timing": "unknown",
        "snapshot_timing": "same_day"
    });
    assert_eq!(
        writer.tool("update_cash_flow_timing", update.clone()).await["changed"],
        true
    );
    assert_eq!(
        writer.tool("update_cash_flow_timing", update).await["changed"],
        false
    );
    writer
        .assert_tool_error(
            "update_cash_flow_timing",
            json!({
                "source_id": "comparison-testing",
                "expected_snapshot_timing": "unknown",
                "snapshot_timing": "next_day"
            }),
            "timing changed",
        )
        .await;
    let response = reader.tool("list_cash_flows", range.clone()).await;
    assert_eq!(
        response["cash_flows"],
        json!([{
            "source_id": "comparison-testing", "date": closing,
            "platform": "Synthetic account", "currency": "USD", "amount": "20",
            "snapshot_timing": "same_day", "uncertain_boundary": false
        }])
    );

    let comparison = reader.tool("compare_snapshots", range.clone()).await;
    assert_eq!(comparison["value_change"], "1125");
    let row = &comparison["platforms"][0];
    assert_eq!(row["fx_effect"], "500");
    assert_eq!(row["net_cash_flows"], "500");
    assert_eq!(row["adjusted_change"], "125");
    assert_eq!(row["adjusted_change_percent"], "6.25");
    let rolled = reader.tool("get_status", json!({"date": closing})).await;
    assert_eq!(rolled["valuations"][0]["invested_amount"], "80");
    assert_eq!(rolled["revision"], unresolved["revision"]);
    assert_eq!(
        rolled["invested_from_cash_flows"],
        json!([{"account_id": account.to_string(), "currency": "USD", "amount": "100"}])
    );
    other
        .assert_tool_error("compare_snapshots", range, "not found")
        .await;
    let overview = reader.tool("get_portfolio_overview", json!({})).await;
    assert!(overview["history"]
        .as_array()
        .unwrap()
        .iter()
        .any(|point| point["date"] == closing && point["value"] == "3125"));
    assert_eq!(
        other.tool("get_portfolio_overview", json!({})).await["history"],
        json!([])
    );
    other
        .tool("change_platforms", json!({"change": {"action": "reset"}}))
        .await;
    let defaults = other.tool("list_platforms", json!({})).await;
    assert_eq!(
        defaults["platforms"].as_array().unwrap().len(),
        worthly_server::portfolio::PlatformConfig::defaults().len() + 1
    );
    let dividend_date = "2024-01-31";
    let dividend_snapshot = reader
        .tool("get_status", json!({"date": dividend_date}))
        .await;
    writer.tool("save_status", json!({
        "date": dividend_date, "expected_revision": dividend_snapshot["revision"],
        "exchange_rates": [{"date": dividend_date, "from_currency": "USD", "to_currency": "CZK", "rate": "22.93"}]
    })).await;
    let summary = reader.tool("get_dividend_summary", json!({})).await;
    assert_eq!(summary["currency"], "CZK");
    assert_eq!(summary["periods"][0]["missing_rates"], 0);
    assert!(summary["periods"][0]["gross"].as_str().is_some());

    let original = reader.tool("get_status", json!({"date": closing})).await;
    let moved = "2024-03-02";
    let replacement = json!({
        "snapshot_id": original["id"], "expected_revision": original["revision"], "date": moved,
        "valuations": [{"account_id": account.to_string(), "currency": "CZK", "balance": "3000"}],
        "exchange_rates": []
    });
    reader
        .assert_tool_error("replace_snapshot", replacement.clone(), "read access only")
        .await;
    assert_eq!(
        writer.tool("replace_snapshot", replacement.clone()).await["revision"],
        "2"
    );
    writer
        .assert_tool_error("replace_snapshot", replacement, "changed")
        .await;
    let current = reader.tool("get_status", json!({"date": moved})).await;
    assert_eq!(current["id"], original["id"]);
    assert_eq!(current["valuations"][0]["currency"], "CZK");
    assert_eq!(current["exchange_rates"], json!([]));
    assert!(reader.tool("get_status", json!({"date": closing})).await["id"].is_null());

    let stale = json!({"snapshot_id": original["id"], "expected_revision": original["revision"]});
    writer
        .assert_tool_error("delete_snapshot", stale, "changed")
        .await;
    let guard = json!({"snapshot_id": current["id"], "expected_revision": current["revision"]});
    other
        .assert_tool_error("delete_snapshot", guard.clone(), "not found")
        .await;
    reader
        .assert_tool_error("delete_snapshot", guard.clone(), "read access only")
        .await;
    assert_eq!(writer.tool("delete_snapshot", guard).await["success"], true);
    assert!(reader.tool("get_status", json!({"date": moved})).await["id"].is_null());
    let original = reader.tool("get_status", json!({"date": opening})).await;
    writer
        .tool(
            "delete_snapshot",
            json!({
                "snapshot_id": original["id"], "expected_revision": original["revision"]
            }),
        )
        .await;
}

async fn verify_dividend_ledger(
    writer: &mut McpClient,
    reader: &mut McpClient,
    other: &mut McpClient,
    account_id: u64,
    other_account_id: u64,
) {
    let payment = json!({
        "account_id": account_id.to_string(), "source_id": "payment-001", "date": "2024-01-31",
        "ticker": "SYN", "amount": "0.1234567890123456789012345678", "currency": "USD",
        "tax": "0", "tax_currency": "GBX",
    });
    let mut second = payment.clone();
    second["source_id"] = json!("payment-002");
    let batch = json!({"dividends": [payment, second]});
    reader
        .assert_tool_error("record_dividends", batch.clone(), "read access only")
        .await;
    assert_eq!(
        writer.tool("record_dividends", batch.clone()).await,
        json!({"inserted": 2, "already_recorded": 0})
    );
    assert_eq!(
        writer.tool("record_dividends", batch).await,
        json!({"inserted": 0, "already_recorded": 2})
    );

    let mut conflict = payment.clone();
    conflict["tax"] = json!("0.001");
    let mut new_payment = payment.clone();
    new_payment["source_id"] = json!("before-conflict");
    writer
        .assert_tool_error(
            "record_dividends",
            json!({"dividends": [new_payment, conflict]}),
            "different details",
        )
        .await;
    let mut foreign = payment.clone();
    foreign["account_id"] = json!(other_account_id.to_string());
    writer
        .assert_tool_error(
            "record_dividends",
            json!({"dividends": [new_payment, foreign]}),
            "in this portfolio",
        )
        .await;
    let mut tax_without_currency = new_payment.clone();
    tax_without_currency
        .as_object_mut()
        .unwrap()
        .remove("tax_currency");
    writer
        .assert_tool_error(
            "record_dividends",
            json!({"dividends": [tax_without_currency]}),
            "both withholding fields",
        )
        .await;

    let saved = reader.tool("list_dividends", json!({})).await;
    assert_eq!(saved["dividends"].as_array().unwrap().len(), 2);
    assert_eq!(saved["dividends"][0]["source_id"], "payment-002");
    for key in ["amount", "currency", "tax", "tax_currency"] {
        assert_eq!(saved["dividends"][0][key], payment[key]);
    }
    assert_eq!(saved["dividends"][0]["platform"], "Synthetic account");
    assert_eq!(
        other.tool("list_dividends", json!({})).await["dividends"],
        json!([])
    );
    assert_eq!(
        reader
            .tool(
                "list_dividends",
                json!({"account_id": other_account_id.to_string()})
            )
            .await["dividends"],
        json!([])
    );

    let mut page_rows = Vec::new();
    for index in 3..=102 {
        let mut row = payment.clone();
        let fields = row.as_object_mut().unwrap();
        fields.insert("source_id".into(), json!(format!("payment-{index:03}")));
        fields.remove("tax");
        fields.remove("tax_currency");
        page_rows.push(row);
    }
    assert_eq!(
        writer
            .tool("record_dividends", json!({"dividends": page_rows}))
            .await["inserted"],
        100
    );
    let filters = json!({"account_id": account_id.to_string(), "from": "2024-01-31", "through": "2024-01-31"});
    let first_page = reader.tool("list_dividends", filters.clone()).await;
    assert_eq!(first_page["dividends"].as_array().unwrap().len(), 100);
    assert_eq!(first_page["dividends"][0]["source_id"], "payment-102");
    assert!(first_page["dividends"][0]["tax"].is_null());
    let mut next = filters;
    next["before"] = first_page["next_before"].clone();
    let next_page = reader.tool("list_dividends", next).await;
    assert_eq!(
        next_page["dividends"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["source_id"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["payment-002", "payment-001"]
    );
    assert!(next_page["next_before"].is_null());
    assert_eq!(
        reader
            .tool("list_dividends", json!({"from": "2024-02-01"}))
            .await["dividends"],
        json!([])
    );
}

async fn seed_portfolio(tx: &mut Transaction<'_, MySql>, username: &str) -> (u64, u64, u64) {
    let user_id = sqlx::query("INSERT INTO users (username, password_hash) VALUES (?, ?)")
        .bind(username)
        .bind("synthetic-non-login-record")
        .execute(&mut **tx)
        .await
        .unwrap()
        .last_insert_id();
    let portfolio_id = sqlx::query("INSERT INTO portfolios (owner_user_id, name) VALUES (?, ?)")
        .bind(user_id)
        .bind("Synthetic portfolio")
        .execute(&mut **tx)
        .await
        .unwrap()
        .last_insert_id();
    sqlx::query("INSERT INTO portfolio_memberships (portfolio_id, user_id) VALUES (?, ?)")
        .bind(portfolio_id)
        .bind(user_id)
        .execute(&mut **tx)
        .await
        .unwrap();
    let account_id = sqlx::query(
        "INSERT INTO tracked_accounts (portfolio_id, name, asset_type) VALUES (?, ?, ?)",
    )
    .bind(portfolio_id)
    .bind("Synthetic account")
    .bind("Stock")
    .execute(&mut **tx)
    .await
    .unwrap()
    .last_insert_id();
    (user_id, portfolio_id, account_id)
}

#[tokio::test]
#[ignore = "requires a disposable, freshly migrated MySQL 8.4 worthly_test database"]
async fn snapshots_are_exact_atomic_and_owner_scoped() {
    let admin = pool("WORTHLY_TEST_ADMIN_URL_FILE", "worthly_test").await;
    let app = pool("WORTHLY_TEST_APP_URL_FILE", "worthly_test").await;
    let user_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&admin)
        .await
        .unwrap();
    assert_eq!(user_count, 0, "test requires an empty database");
    let mut tx = admin.begin().await.unwrap();
    let (owner, portfolio, account) = seed_portfolio(&mut tx, "synthetic-owner-one").await;
    let (other, other_portfolio, other_account) =
        seed_portfolio(&mut tx, "synthetic-owner-two").await;
    sqlx::query("INSERT INTO portfolio_memberships (portfolio_id, user_id) VALUES (?, ?)")
        .bind(portfolio)
        .bind(other)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let date = NaiveDate::from_ymd_opt(2025, 1, 31).unwrap();
    let data = SnapshotData {
        date,
        valuations: vec![
            Valuation {
                account_id: account,
                currency: Currency::Eur,
                balance: Some(Decimal::MAX),
                invested_amount: Some(
                    Decimal::from_str_exact("12.345678901234567890123456789").unwrap(),
                ),
            },
            Valuation {
                account_id: account,
                currency: Currency::Usd,
                balance: None,
                invested_amount: Some(Decimal::ZERO),
            },
        ],
        exchange_rates: vec![ExchangeRate {
            from_currency: Currency::Eur,
            to_currency: Currency::Czk,
            rate_date: date.pred_opt().unwrap(),
            rate: Decimal::from_str_exact("1.0000000000000000000000000001").unwrap(),
        }],
    };
    let snapshots = Snapshots::new(app.clone());

    let mut invalid_account = data.clone();
    invalid_account.valuations[1].account_id = other_account;
    assert!(matches!(
        snapshots.create(owner, portfolio, &invalid_account).await,
        Err(SnapshotError::Invalid(
            "tracked account is not in this portfolio"
        ))
    ));

    let version = snapshots.create(owner, portfolio, &data).await.unwrap();
    assert_eq!(version.revision, 1);
    assert_eq!(
        snapshots.get(owner, portfolio, version.id).await.unwrap(),
        (version, data.clone())
    );
    assert!(matches!(
        snapshots.create(owner, portfolio, &data).await,
        Err(SnapshotError::DateConflict)
    ));
    assert!(matches!(
        snapshots.get(other, portfolio, version.id).await,
        Err(SnapshotError::NotFound)
    ));
    assert!(matches!(
        snapshots.get(other, other_portfolio, version.id).await,
        Err(SnapshotError::NotFound)
    ));
    assert!(matches!(
        snapshots.replace(other, portfolio, version, &data).await,
        Err(SnapshotError::NotFound)
    ));
    assert!(matches!(
        snapshots
            .replace(other, other_portfolio, version, &data)
            .await,
        Err(SnapshotError::NotFound)
    ));

    let mut invalid_rate = data.clone();
    invalid_rate.date = date.succ_opt().unwrap();
    invalid_rate.valuations[0].balance = Some(Decimal::ONE);
    invalid_rate
        .exchange_rates
        .push(data.exchange_rates[0].clone());
    assert!(matches!(
        snapshots
            .replace(owner, portfolio, version, &invalid_rate)
            .await,
        Err(SnapshotError::Invalid("duplicate exchange-rate pair"))
    ));
    assert_eq!(
        snapshots.get(owner, portfolio, version.id).await.unwrap(),
        (version, data.clone())
    );

    let mut first = data.clone();
    first.valuations[0].balance = Some(Decimal::ONE);
    let mut second = data.clone();
    second.valuations[0].balance = Some(Decimal::TWO);
    let (first_result, second_result) = tokio::join!(
        snapshots.replace(owner, portfolio, version, &first),
        snapshots.replace(owner, portfolio, version, &second)
    );
    let (updated, expected) = match (first_result, second_result) {
        (Ok(updated), Err(SnapshotError::StaleRevision)) => (updated, first),
        (Err(SnapshotError::StaleRevision), Ok(updated)) => (updated, second),
        outcome => panic!("expected exactly one successful replacement: {outcome:?}"),
    };
    assert_eq!(updated.revision, 2);
    assert_eq!(
        snapshots.get(owner, portfolio, updated.id).await.unwrap(),
        (updated, expected)
    );

    for sql in [
        "UPDATE users SET username = username WHERE FALSE",
        "SELECT version FROM _sqlx_migrations WHERE FALSE",
        "CREATE TABLE app_should_not_create_tables (id INT)",
    ] {
        assert!(sqlx::raw_sql(sql).execute(&app).await.is_err(), "{sql}");
    }
    exercise_earnings(&admin, app, owner, other).await;
}

async fn earnings_request(
    app: &Router,
    cookie: &str,
    method: Method,
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header(header::COOKIE, cookie)
                .header(header::ORIGIN, "http://127.0.0.1:8080")
                .header("X-Worthly-Request", "1")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 16 * 1024).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn exercise_earnings(admin: &MySqlPool, app: MySqlPool, owner: u64, other: u64) {
    let mut cookies = Vec::new();
    for (user, token) in [(owner, [12; 32]), (other, [13; 32])] {
        sqlx::query("INSERT INTO sessions (token_hash, user_id, expires_at) VALUES (?, ?, UTC_TIMESTAMP() + INTERVAL 1 HOUR)")
            .bind(&Sha256::digest(token)[..])
            .bind(user)
            .execute(admin).await.unwrap();
        cookies.push(format!("__Host-worthly-session={}", hex::encode(token)));
    }
    let [owner, other] = cookies.as_slice() else {
        unreachable!()
    };
    let app = api::router(
        api::AppState::new(app, HeaderValue::from_static("http://127.0.0.1:8080")).unwrap(),
    );
    let entry = json!({
        "period": "2025-01-01", "currency": "CZK", "paid_on": "2025-02-15",
        "amounts": {"gross_pay": "1000.000000000000000000001", "net_pay": "800.00",
            "espp_deduction": "0", "espp_refund": "20.25", "mortgage_principal": "45.50"},
        "principal_estimated": true
    });
    let path = "/api/earnings";
    let (status, created) = earnings_request(&app, owner, Method::POST, path, entry.clone()).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["revision"], "1");
    assert_eq!(
        earnings_request(&app, owner, Method::POST, path, entry.clone())
            .await
            .0,
        StatusCode::CONFLICT
    );
    let mut invalid = entry.clone();
    invalid["period"] = json!("2025-01-02");
    assert_eq!(
        earnings_request(&app, owner, Method::POST, path, invalid)
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let mut inexact = entry.clone();
    inexact["amounts"]["net_pay"] = json!(800.01);
    assert_eq!(
        earnings_request(&app, owner, Method::POST, path, inexact)
            .await
            .0,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    let target = format!("{path}/{}", created["id"].as_str().unwrap());
    let mut changed = entry;
    changed["amounts"]["net_pay"] = json!("810.00");
    let replacement = json!({"revision": "1", "entry": changed});
    assert_eq!(
        earnings_request(&app, other, Method::PUT, &target, replacement.clone())
            .await
            .0,
        StatusCode::CONFLICT
    );
    let (status, edited) =
        earnings_request(&app, owner, Method::PUT, &target, replacement.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(edited["revision"], "2");
    assert_eq!(
        earnings_request(&app, owner, Method::PUT, &target, replacement)
            .await
            .0,
        StatusCode::CONFLICT
    );

    let settings = json!({"assumptions": {"weekdays": 260, "holidays": 10, "time_off": 25, "espp_discount_percent": "15"}});
    assert_eq!(
        earnings_request(
            &app,
            owner,
            Method::PUT,
            "/api/earnings/settings",
            settings.clone()
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        earnings_request(&app, owner, Method::PUT, "/api/earnings/settings", settings)
            .await
            .0,
        StatusCode::CONFLICT
    );
    let (status, reloaded) = earnings_request(&app, owner, Method::GET, path, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reloaded["records"], json!([edited]));
    assert_eq!(
        reloaded["records"][0]["entry"]["amounts"]["gross_pay"],
        "1000.000000000000000000001"
    );
    assert_eq!(
        reloaded["records"][0]["entry"]["amounts"]["bank_transfer"],
        Value::Null
    );
    assert_eq!(
        reloaded["contractor"]["assumptions"]["espp_discount_percent"],
        "15"
    );
    let (_, isolated) = earnings_request(&app, other, Method::GET, path, Value::Null).await;
    assert_eq!(isolated, json!({"records": [], "contractor": null}));
}

#[tokio::test]
#[ignore = "requires a disposable, empty MySQL 8.4 worthly_upgrade_test database"]
async fn migrations_upgrade_existing_rows_and_detect_dirty_metadata() {
    let database = "worthly_upgrade_test";
    let admin = pool("WORTHLY_TEST_UPGRADE_ADMIN_URL_FILE", database).await;
    let migration_options = test_options("WORTHLY_TEST_UPGRADE_MIGRATION_URL_FILE", database);
    let mut migration = MySqlConnection::connect_with(&migration_options)
        .await
        .unwrap();
    let table_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = DATABASE()",
    )
    .fetch_one(&admin)
    .await
    .unwrap();
    assert_eq!(table_count, 0, "test requires an empty database");
    MIGRATOR.run_to(3, &mut migration).await.unwrap();

    let username = "synthetic-upgrade-owner";
    let id = sqlx::query("INSERT INTO users (username, password_hash) VALUES (?, ?)")
        .bind(username)
        .bind("synthetic-non-login-record")
        .execute(&admin)
        .await
        .unwrap()
        .last_insert_id();

    // An empty conflicting table makes migration 5 fail after its dirty marker is written.
    sqlx::query("CREATE TABLE snapshots (test_placeholder INT)")
        .execute(&admin)
        .await
        .unwrap();
    assert!(matches!(
        MIGRATOR.run(&mut migration).await,
        Err(MigrateError::ExecuteMigration(_, 5))
    ));
    migration.close().await.unwrap();
    let mut migration = MySqlConnection::connect_with(&migration_options)
        .await
        .unwrap();
    assert!(matches!(
        MIGRATOR.run(&mut migration).await,
        Err(MigrateError::Dirty(5))
    ));
    migration.close().await.unwrap();

    sqlx::query("DROP TABLE snapshots")
        .execute(&admin)
        .await
        .unwrap();
    sqlx::query("DELETE FROM _sqlx_migrations WHERE version = 5 AND success = FALSE")
        .execute(&admin)
        .await
        .unwrap();

    let mut migration = MySqlConnection::connect_with(&migration_options)
        .await
        .unwrap();
    MIGRATOR.run(&mut migration).await.unwrap();
    MIGRATOR.run(&mut migration).await.unwrap();
    let applied: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM _sqlx_migrations WHERE success")
        .fetch_one(&admin)
        .await
        .unwrap();
    assert_eq!(applied as usize, MIGRATOR.iter().count());
    let preserved_username: String = sqlx::query_scalar("SELECT username FROM users WHERE id = ?")
        .bind(id)
        .fetch_one(&admin)
        .await
        .unwrap();
    assert_eq!(preserved_username, username);
}
