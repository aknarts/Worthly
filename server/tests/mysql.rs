use chrono::NaiveDate;
use rust_decimal::Decimal;
use sqlx::migrate::MigrateError;
use sqlx::mysql::MySqlConnectOptions;
use sqlx::{Connection, MySql, MySqlConnection, MySqlPool, Transaction};
use std::path::Path;
use worthly_server::snapshots::{
    Currency, ExchangeRate, SnapshotData, SnapshotError, Snapshots, Valuation,
};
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
