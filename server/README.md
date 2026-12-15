# Worthly database

The backend crate uses MySQL 8.4 with InnoDB. The migration command applies the embedded SQL files. The snapshot store uses a separate connection with runtime permissions. Snapshot dates are unique within each portfolio. A snapshot replacement requires the current revision and commits the date, valuations, and rates together.

Monetary values and rates use `DECIMAL(57, 28)`, which accommodates the integer range and fractional precision of `rust_decimal::Decimal`. A valuation records the native currency and stores unknown balance and invested amounts as SQL `NULL`. A stored rate retains its currency pair and effective date.

## Set up the database

Use an administrator to create the database and two MySQL accounts. This example uses a Unix socket and local accounts. Save the generated passwords directly to protected credential files. Configure MySQL with a trusted TLS certificate and accounts restricted to the host running Worthly.

```sql
CREATE DATABASE worthly CHARACTER SET utf8mb4;
CREATE USER 'worthly_migrate'@'localhost' IDENTIFIED BY RANDOM PASSWORD REQUIRE SSL;
CREATE USER 'worthly_app'@'localhost' IDENTIFIED BY RANDOM PASSWORD REQUIRE SSL;
GRANT CREATE, REFERENCES ON worthly.* TO 'worthly_migrate'@'localhost';
GRANT CREATE, SELECT, INSERT, UPDATE ON worthly._sqlx_migrations
    TO 'worthly_migrate'@'localhost';
```

In the migration credential file, put one MySQL URL selecting `worthly` with the migration account. Percent-encode special characters in the password and URL parameters. Keep the file outside the repository and restrict it to the user running the command. The hostname in the URL must match the server's certificate, including when using the `socket` parameter for a Unix socket. Use the `ssl-ca` parameter to point to a local CA certificate for a private CA.

From the repository root, run the migration command with Rust 1.94 or later.

```sh
WORTHLY_MIGRATION_DATABASE_URL_FILE=/path/to/migration-url \
  cargo run --locked --manifest-path server/Cargo.toml --bin worthly-migrate
```

After migration succeeds, grant the runtime account the permissions required by the snapshot store.

```sql
GRANT SELECT ON worthly.portfolios TO 'worthly_app'@'localhost';
GRANT SELECT ON worthly.portfolio_memberships TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT, UPDATE ON worthly.snapshots TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT, DELETE ON worthly.valuations TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT, DELETE ON worthly.exchange_rates TO 'worthly_app'@'localhost';
```

## Upgrade and recover

Take a verified backup before applying new migrations and keep application writes paused until they succeed. The command applies pending versions and checks previously applied migrations against their recorded checksums. Add a new migration for a schema change.

MySQL commits schema statements separately from SQLx's success marker. An interruption can leave an applied table creation with a failed marker in `_sqlx_migrations`. Each initial migration creates one table, so its effects can be inspected independently. [MySQL atomic DDL](https://dev.mysql.com/doc/refman/8.4/en/atomic-ddl.html)

If migration reports a failed version, keep the application stopped. Use an administrator to inspect that version's SQL, the failed row, and the actual table definitions. For an initial table-creation migration, move the schema back to its pre-migration state. If the table was newly created and you have verified it is empty and has no dependent objects, remove that table. If the table contains data, dependencies exist, or the pre-migration state is uncertain, restore the verified pre-upgrade backup. Once the schema is back in its pre-migration state, remove only that version's unsuccessful metadata row if it still exists and rerun the migration command. Verify migration success before resuming the app.

## Integration checks

Use a disposable MySQL 8.4 instance with two empty databases named `worthly_test` and `worthly_upgrade_test`. Apply the migrations and runtime grants above to `worthly_test`. Create the two migration grants for `worthly_upgrade_test` and leave it empty so the test can exercise an upgrade. Point the four variables below at protected URL files using the corresponding accounts and database names.

| Variable | Account | Database |
| --- | --- | --- |
| `WORTHLY_TEST_ADMIN_URL_FILE` | Test administrator for synthetic fixtures | `worthly_test` |
| `WORTHLY_TEST_APP_URL_FILE` | Runtime account | `worthly_test` |
| `WORTHLY_TEST_UPGRADE_ADMIN_URL_FILE` | Test administrator for upgrade fixtures | `worthly_upgrade_test` |
| `WORTHLY_TEST_UPGRADE_MIGRATION_URL_FILE` | Migration account | `worthly_upgrade_test` |

```sh
cargo test --locked --manifest-path server/Cargo.toml --test mysql -- --ignored
```
