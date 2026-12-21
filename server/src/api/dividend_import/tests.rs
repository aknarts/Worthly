use super::*;
use axum::{
    body::{to_bytes, Body},
    http::{header, HeaderValue, Request},
    Router,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::MySqlPool;
use std::{fs::OpenOptions, io::Write, path::Path};
use tower::ServiceExt;

const ORIGIN: &str = "http://127.0.0.1:8080";

async fn pool(variable: &str) -> MySqlPool {
    let path = std::env::var_os(variable).expect("configuration for disposable MySQL");
    let options = crate::database_options(Path::new(&path)).unwrap();
    assert_eq!(options.get_database(), Some("worthly_mcp_test"));
    MySqlPool::connect_with(options).await.unwrap()
}

async fn account(pool: &MySqlPool, username: &str, session_hash: &[u8]) -> (u64, String) {
    crate::owners::provision(pool, username, "Synthetic dividend import", "fixture")
        .await
        .unwrap();
    let (user_id, portfolio_id): (u64, u64) = sqlx::query_as(
        "SELECT u.id, p.id FROM users u JOIN portfolios p ON p.owner_user_id = u.id WHERE u.username = ?",
    ).bind(username).fetch_one(pool).await.unwrap();
    sqlx::query("INSERT INTO sessions (token_hash, user_id, expires_at) VALUES (?, ?, TIMESTAMPADD(HOUR, 1, UTC_TIMESTAMP()))")
        .bind(session_hash).bind(user_id).execute(pool).await.unwrap();
    let account_id = sqlx::query("INSERT INTO tracked_accounts (portfolio_id, name, asset_type) VALUES (?, 'Trading 212', 'Stock')")
        .bind(portfolio_id).execute(pool).await.unwrap().last_insert_id().to_string();
    (portfolio_id, account_id)
}

fn payment(account_id: &str, source: &str, date: &str) -> DividendInput {
    DividendInput {
        account_id: account_id.to_owned(),
        source_id: source.to_owned(),
        date: date.to_owned(),
        ticker: "SYN".to_owned(),
        amount: "0.1234567890123456789012345678".to_owned(),
        currency: "USD".to_owned(),
        tax: None,
        tax_currency: None,
    }
}

async fn apply_request(app: &Router, session: &[u8; 32], id: &str) -> (StatusCode, Value) {
    decide(app, session, id, json!({})).await
}

async fn decide(
    app: &Router,
    session: &[u8; 32],
    id: &str,
    decisions: Value,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::post("/api/dividends/import/trading212/apply")
                .header(header::ORIGIN, ORIGIN)
                .header(
                    header::COOKIE,
                    format!("__Host-worthly-session={}", hex::encode(session)),
                )
                .header(header::CONTENT_TYPE, "application/json")
                .header("X-Worthly-Request", "1")
                .body(Body::from(
                    json!({"preview_id": id, "decisions": decisions}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
#[ignore = "requires a disposable worthly_mcp_test MySQL 8.4 database"]
async fn preview_is_session_scoped_and_apply_rechecks_history() {
    let admin = pool("WORTHLY_TEST_MCP_ADMIN_URL_FILE").await;
    let app_pool = pool("WORTHLY_TEST_MCP_APP_URL_FILE").await;
    let token = [71; 32];
    let other_token = [72; 32];
    let hash: [u8; 32] = Sha256::digest(token).into();
    let (portfolio, account_id) = account(&admin, "synthetic-trading212", &hash).await;
    account(
        &admin,
        "synthetic-trading212-other",
        &Sha256::digest(other_token),
    )
    .await;
    let state = AppState::new(app_pool, HeaderValue::from_static(ORIGIN)).unwrap();
    let app = super::super::router(state.clone());
    let base_payment = payment(&account_id, "trading212:synthetic-a", "2026-03-20");
    let preview = |extra| trading212::History {
        dividends: extra,
        missing_gross: 0,
    };
    let prepare = |history| prepare_preview(&state, hash, portfolio, account_id.clone(), history);

    let draft = prepare(preview(vec![base_payment.clone()]))
        .await
        .unwrap_or_else(|error| panic!("{}", error.message));
    assert_eq!(draft.new_payments, 1);
    let id = draft.preview_id.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM dividends WHERE portfolio_id = ?")
        .bind(portfolio)
        .fetch_one(&admin)
        .await
        .unwrap();
    assert_eq!(count, 0);
    assert_eq!(
        apply_request(&app, &other_token, &id).await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        apply_request(&app, &token, &id).await,
        (
            StatusCode::OK,
            json!({"inserted": 1, "already_recorded": 0, "needs_review": 0, "conflicts": 0})
        )
    );
    assert_eq!(
        apply_request(&app, &token, &id).await.0,
        StatusCode::CONFLICT
    );
    let stored: String =
        sqlx::query_scalar("SELECT CAST(amount AS CHAR) FROM dividends WHERE portfolio_id = ?")
            .bind(portfolio)
            .fetch_one(&admin)
            .await
            .unwrap();
    assert_eq!(stored, base_payment.amount);

    let replay = prepare(preview(vec![base_payment.clone()]))
        .await
        .unwrap_or_else(|error| panic!("{}", error.message));
    assert_eq!(replay.already_recorded, 1);
    assert!(replay.preview_id.is_none());

    let new_payment = payment(&account_id, "trading212:synthetic-b", "2026-03-21");
    let staged = prepare(preview(vec![base_payment.clone(), new_payment]))
        .await
        .unwrap_or_else(|error| panic!("{}", error.message));
    let id = staged.preview_id.unwrap();
    dividends::record(
        admin.begin().await.unwrap(),
        portfolio,
        crate::dividends::RecordDividends {
            dividends: vec![payment(&account_id, "workbook:synthetic", "2026-03-21")],
        },
    )
    .await
    .unwrap_or_else(|error| panic!("{}", error.message));
    let (status, result) = apply_request(&app, &token, &id).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        result,
        json!({"inserted": 0, "already_recorded": 2, "needs_review": 0, "conflicts": 0})
    );
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dividends WHERE portfolio_id = ? AND source_id LIKE 'trading212:%'",
    )
    .bind(portfolio)
    .fetch_one(&admin)
    .await
    .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
#[ignore = "requires a disposable worthly_mcp_test MySQL 8.4 database"]
async fn workbook_matches_keep_withholding_and_ambiguous_payments_can_be_reviewed() {
    let admin = pool("WORTHLY_TEST_MCP_ADMIN_URL_FILE").await;
    let app_pool = pool("WORTHLY_TEST_MCP_APP_URL_FILE").await;
    let token = [84; 32];
    let hash: [u8; 32] = Sha256::digest(token).into();
    let (portfolio, account_id) =
        account(&admin, "synthetic-trading212-reconciliation", &hash).await;
    let state = AppState::new(app_pool, HeaderValue::from_static(ORIGIN)).unwrap();
    let app = super::super::router(state.clone());

    let mut known = payment(
        &account_id,
        "investment-ods:dividend-data:row:1",
        "2026-03-20",
    );
    known.amount = "0.12".into();
    known.tax = Some("0.02".into());
    known.tax_currency = Some("USD".into());
    let mut unclear = known.clone();
    unclear.source_id = "investment-ods:dividend-data:row:2".into();
    unclear.date = "2026-03-23".into();
    unclear.currency = "CZK".into();
    dividends::record(
        admin.begin().await.unwrap(),
        portfolio,
        crate::dividends::RecordDividends {
            dividends: vec![known.clone(), unclear.clone()],
        },
    )
    .await
    .unwrap_or_else(|error| panic!("{}", error.message));

    let mut exact = payment(&account_id, "trading212:synthetic-exact", "2026-03-20");
    exact.ticker = "SYN_US_EQ".into();
    let mut review = exact.clone();
    review.source_id = "trading212:synthetic-review".into();
    review.date = "2026-03-23".into();
    let mut newer = exact.clone();
    newer.source_id = "trading212:synthetic-new".into();
    newer.ticker = "NEW_US_EQ".into();

    let payments = vec![exact, review.clone(), newer];
    let prepare = || {
        prepare_preview(
            &state,
            hash,
            portfolio,
            account_id.clone(),
            trading212::History {
                dividends: payments.clone(),
                missing_gross: 0,
            },
        )
    };
    let preview = prepare()
        .await
        .unwrap_or_else(|error| panic!("{}", error.message));
    assert_eq!(preview.new_payments, 1);
    assert_eq!(preview.matches, 1);
    assert_eq!(preview.possible_duplicates.len(), 1);
    let id = preview.preview_id.unwrap();
    let result = decide(&app, &token, &id, json!({(review.source_id.clone()): {"action":"match", "recorded_source_id":"not-in-preview"}})).await;
    assert_eq!(result.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        apply_request(&app, &token, &id).await,
        (
            StatusCode::OK,
            json!({"inserted":1,"already_recorded":1,"needs_review":1,"conflicts":0})
        )
    );

    let preview = prepare()
        .await
        .unwrap_or_else(|error| panic!("{}", error.message));
    assert_eq!(preview.new_payments, 0);
    assert_eq!(preview.already_recorded, 2);
    let id = preview.preview_id.unwrap();
    assert_eq!(decide(&app, &token, &id, json!({(review.source_id.clone()): {"action":"match", "recorded_source_id": unclear.source_id}})).await,
        (StatusCode::OK, json!({"inserted":0,"already_recorded":3,"needs_review":0,"conflicts":0})));
    let preview = prepare()
        .await
        .unwrap_or_else(|error| panic!("{}", error.message));
    assert_eq!(preview.already_recorded, 3);
    assert!(preview.preview_id.is_none());
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dividends WHERE portfolio_id = ? AND tax IS NOT NULL",
    )
    .bind(portfolio)
    .fetch_one(&admin)
    .await
    .unwrap();
    assert_eq!(count, 2);

    let existing = payment(
        &account_id,
        "investment-ods:dividend-data:row:3",
        "2026-03-26",
    );
    dividends::record(
        admin.begin().await.unwrap(),
        portfolio,
        crate::dividends::RecordDividends {
            dividends: vec![existing],
        },
    )
    .await
    .unwrap_or_else(|error| panic!("{}", error.message));
    let mut separate = payment(&account_id, "trading212:synthetic-separate", "2026-03-26");
    separate.amount = "0.28".into();
    let prepare = || {
        prepare_preview(
            &state,
            hash,
            portfolio,
            account_id.clone(),
            trading212::History {
                dividends: vec![separate.clone()],
                missing_gross: 0,
            },
        )
    };
    let preview = prepare()
        .await
        .unwrap_or_else(|error| panic!("{}", error.message));
    assert_eq!(preview.possible_duplicates.len(), 1);
    assert_eq!(
        decide(
            &app,
            &token,
            &preview.preview_id.unwrap(),
            json!({(separate.source_id.clone()): {"action":"keep_separate"}})
        )
        .await,
        (
            StatusCode::OK,
            json!({"inserted":1,"already_recorded":0,"needs_review":0,"conflicts":0})
        )
    );
    let replay = prepare()
        .await
        .unwrap_or_else(|error| panic!("{}", error.message));
    assert_eq!(replay.already_recorded, 1);
    assert!(replay.preview_id.is_none());
}

#[tokio::test]
#[ignore = "requires a disposable worthly_mcp_test MySQL 8.4 database"]
async fn latest_recorded_includes_matches_and_scopes_the_broker_source() {
    let admin = pool("WORTHLY_TEST_MCP_ADMIN_URL_FILE").await;
    let app_pool = pool("WORTHLY_TEST_MCP_APP_URL_FILE").await;
    let token = [86; 32];
    let (portfolio, account_id) = account(
        &admin,
        "synthetic-trading212-latest",
        &Sha256::digest(token),
    )
    .await;
    let other_token = [87; 32];
    let (other_portfolio, other_account) = account(
        &admin,
        "synthetic-trading212-latest-other",
        &Sha256::digest(other_token),
    )
    .await;
    let second_platform = sqlx::query(
        "INSERT INTO tracked_accounts (portfolio_id, name, asset_type) VALUES (?, 'Second platform', 'Stock')",
    )
    .bind(portfolio)
    .execute(&admin)
    .await
    .unwrap()
    .last_insert_id()
    .to_string();
    let matched = payment(&account_id, "workbook:matched", "2026-03-21");
    let mut tx = admin.begin().await.unwrap();
    dividends::record_in(
        &mut tx,
        portfolio,
        vec![
            payment(&account_id, "trading212:direct", "2026-03-20"),
            matched.clone(),
            payment(&account_id, "workbook:unmatched", "2026-03-25"),
            payment(&account_id, "trading212-demo:direct", "2026-03-24"),
            payment(&second_platform, "trading212:direct", "2026-03-26"),
        ],
    )
    .await
    .unwrap_or_else(|error| panic!("{}", error.message));
    reconciliation::save_links(
        &mut tx,
        portfolio,
        account_id.parse().unwrap(),
        vec![reconciliation::Link::new(
            &payment(&account_id, "trading212:matched", &matched.date),
            matched.source_id,
        )],
    )
    .await
    .unwrap_or_else(|error| panic!("{}", error.message));
    dividends::record_in(
        &mut tx,
        other_portfolio,
        vec![payment(&other_account, "trading212:direct", "2026-03-27")],
    )
    .await
    .unwrap_or_else(|error| panic!("{}", error.message));
    tx.commit().await.unwrap();

    let app =
        super::super::router(AppState::new(app_pool, HeaderValue::from_static(ORIGIN)).unwrap());
    for (platform, demo, token, expected) in [
        ("Trading%20212", false, token, json!("2026-03-21")),
        ("Trading%20212", true, token, json!("2026-03-24")),
        ("Second%20platform", false, token, json!("2026-03-26")),
        ("Second%20platform", true, token, Value::Null),
        ("Trading%20212", false, other_token, json!("2026-03-27")),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::get(format!("/api/dividends/import/trading212/latest-recorded?platform={platform}&demo={demo}"))
                    .header(header::COOKIE, format!("__Host-worthly-session={}", hex::encode(token)))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), expected);
    }
}

#[tokio::test]
#[ignore = "requires a disposable worthly_mcp_test MySQL 8.4 database"]
async fn remembered_connection_is_encrypted_and_scoped_after_restart() {
    let admin = pool("WORTHLY_TEST_MCP_ADMIN_URL_FILE").await;
    let app = pool("WORTHLY_TEST_MCP_APP_URL_FILE").await;
    let (portfolio, account_id) = account(&admin, "synthetic-trading212-remember", &[82; 32]).await;
    let account_id = account_id.parse::<u64>().unwrap();
    let (other, other_account) = account(&admin, "synthetic-trading212-unrelated", &[83; 32]).await;
    let other_account = other_account.parse::<u64>().unwrap();
    let mut random = [0; 32];
    getrandom::fill(&mut random).unwrap();
    let path = std::env::temp_dir().join(format!(
        "worthly-test-connection-key-{}",
        std::process::id()
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    writeln!(options.open(&path).unwrap(), "{}", hex::encode(random)).unwrap();
    let key = connections::ConnectionKey::load(&path).unwrap();
    key.save(
        &app,
        portfolio,
        account_id,
        false,
        &connections::Credentials {
            key: "synthetic-key".into(),
            secret: Some("synthetic-secret".into()),
        },
    )
    .await
    .unwrap_or_else(|error| panic!("{}", error.message));
    let reloaded = connections::ConnectionKey::load(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    let credentials = reloaded
        .read(&app, portfolio, account_id, false)
        .await
        .ok()
        .flatten()
        .unwrap();
    assert_eq!(credentials.key, "synthetic-key");
    assert_eq!(credentials.secret.as_deref(), Some("synthetic-secret"));
    assert!(reloaded
        .read(&app, portfolio, account_id, true)
        .await
        .ok()
        .flatten()
        .is_none());
    assert!(reloaded
        .read(&app, other, other_account, false)
        .await
        .ok()
        .flatten()
        .is_none());
    let entries = connections::list(&app, portfolio).await.ok().unwrap();
    assert_eq!(
        serde_json::to_value(entries).unwrap(),
        json!([{"platform":"Trading 212","demo":false}])
    );
    let bytes: Vec<u8> =
        sqlx::query_scalar("SELECT credentials FROM trading212_connections WHERE portfolio_id = ?")
            .bind(portfolio)
            .fetch_one(&admin)
            .await
            .unwrap();
    assert!(!bytes.windows(13).any(|window| window == b"synthetic-key"));
    sqlx::query("INSERT INTO trading212_connections VALUES (?, ?, FALSE, ?)")
        .bind(other)
        .bind(other_account)
        .bind(bytes)
        .execute(&admin)
        .await
        .unwrap();
    assert!(reloaded
        .read(&app, other, other_account, false)
        .await
        .is_err());
    assert!(connections::forget(&app, portfolio, account_id, false)
        .await
        .is_ok());
    assert!(reloaded
        .read(&app, portfolio, account_id, false)
        .await
        .ok()
        .flatten()
        .is_none());
}
