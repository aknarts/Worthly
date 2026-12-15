use axum::http::HeaderValue;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use sqlx::migrate::MigrateError;
use sqlx::mysql::MySqlConnectOptions;
use sqlx::{Connection, MySql, MySqlConnection, MySqlPool, Transaction};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout, Command},
};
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
    let tools = writer.request("tools/list", json!({})).await;
    assert_eq!(tools["tools"].as_array().unwrap().len(), 6);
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
        "SELECT id FROM users WHERE FALSE",
        "SELECT version FROM _sqlx_migrations WHERE FALSE",
        "CREATE TABLE app_should_not_create_tables (id INT)",
    ] {
        assert!(sqlx::raw_sql(sql).execute(&app).await.is_err(), "{sql}");
    }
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
