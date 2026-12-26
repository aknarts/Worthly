# Worthly database

The backend crate serves the Worthly JSON API using MySQL 8.4 with InnoDB. The migration command and API use distinct database accounts. Snapshot dates are unique within each portfolio. A snapshot replacement requires the current revision and commits the date, valuations, and rates together.

Monetary values and rates use `DECIMAL(57, 28)`, which accommodates the integer range and fractional precision of `rust_decimal::Decimal`. A valuation records the native currency and stores unknown balance and invested amounts as SQL `NULL`. A stored rate retains its currency pair and effective date.

## Set up the database

Use an administrator to create the database and three MySQL accounts. This example uses a Unix socket and local accounts. Save the generated passwords directly to protected credential files. Configure MySQL with a trusted TLS certificate and accounts restricted to the host running Worthly.

```sql
CREATE DATABASE worthly CHARACTER SET utf8mb4;
CREATE USER 'worthly_migrate'@'localhost' IDENTIFIED BY RANDOM PASSWORD REQUIRE SSL;
CREATE USER 'worthly_app'@'localhost' IDENTIFIED BY RANDOM PASSWORD REQUIRE SSL;
CREATE USER 'worthly_owner'@'localhost' IDENTIFIED BY RANDOM PASSWORD REQUIRE SSL;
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

After migration succeeds, grant the runtime account the permissions required by the portfolio API.

```sql
GRANT SELECT ON worthly.portfolios TO 'worthly_app'@'localhost';
GRANT SELECT ON worthly.portfolio_memberships TO 'worthly_app'@'localhost';
GRANT SELECT (id, username, password_hash) ON worthly.users TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT, DELETE ON worthly.sessions TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT, UPDATE, DELETE ON worthly.tracked_accounts TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT, UPDATE, DELETE ON worthly.snapshots TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT, DELETE ON worthly.valuations TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT, DELETE ON worthly.exchange_rates TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT, UPDATE (password_hash) ON worthly.users TO 'worthly_owner'@'localhost';
GRANT SELECT, INSERT ON worthly.portfolios TO 'worthly_owner'@'localhost';
GRANT SELECT, INSERT ON worthly.portfolio_memberships TO 'worthly_owner'@'localhost';
GRANT SELECT, DELETE ON worthly.sessions TO 'worthly_owner'@'localhost';
GRANT SELECT, INSERT ON worthly.dividends TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT ON worthly.dividend_source_links TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT ON worthly.cash_flows TO 'worthly_app'@'localhost';
GRANT UPDATE (effective_on, boundary_known) ON worthly.cash_flows TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT, UPDATE ON worthly.earnings TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT, UPDATE ON worthly.earnings_settings TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT, UPDATE, DELETE ON worthly.trading212_connections TO 'worthly_app'@'localhost';
GRANT SELECT ON worthly.agent_credentials TO 'worthly_app'@'localhost';
GRANT SELECT, INSERT, UPDATE (revoked_at) ON worthly.agent_credentials TO 'worthly_owner'@'localhost';
```

## Provision an owner and run the API

Put the provisioning and runtime MySQL URLs in separate protected credential files using the same URL format as the migration account. Provision an owner from the host. The command prompts for a password without displaying it.

```sh
WORTHLY_OWNER_DATABASE_URL_FILE=/path/to/owner-url \
  cargo run --locked --manifest-path server/Cargo.toml --bin worthly-owner -- add owner Worthly
```

The `reset-password <username>` subcommand uses the same provisioning account and revokes existing browser sessions. Keep that account available only on the host. The API has no public account registration.

```sh
WORTHLY_DATABASE_URL_FILE=/path/to/app-url \
  cargo run --locked --manifest-path server/Cargo.toml --bin worthly-server
```

When Trunk serves the frontend on `http://127.0.0.1:8080`, it proxies `/api/` to the backend at `127.0.0.1:8081`. Sign in from the frontend address. For a private HTTPS reverse proxy, set `WORTHLY_ORIGIN` to the exact browser origin and serve the frontend and API on that same origin. The API binds exclusively to loopback. Browser sessions expire after eight hours.

## Local MCP access

The local MCP server runs over standard input and output and calls the Worthly backend on loopback. The backend must be running. Use the host provisioning account to find your portfolio ID and issue one credential per client. Run these commands from the app checkout.

```sh
export WORTHLY_OWNER_DATABASE_URL_FILE=/path/to/owner-url
cargo build --locked --manifest-path server/Cargo.toml --bin worthly-mcp --bin worthly-agent
server/target/debug/worthly-agent portfolios owner
server/target/debug/worthly-agent issue owner 1 codex write /private/path/worthly-codex.token
```

Replace `1` with the numeric portfolio ID returned by `portfolios`. A `write` credential allows reads and direct saves. Use `read` for a client that only needs lookup. The command creates a new token file with mode `0600` on Unix. Keep it outside tracked files. Each credential expires after 90 days. Use `worthly-agent list <username> <portfolio-id>` to find credential IDs and `worthly-agent revoke <username> <credential-id>` to revoke access.

Configure Codex with the absolute binary path and the token **file path**. Other stdio MCP clients use the same command and environment variable.

```sh
codex mcp add worthly --env WORTHLY_MCP_TOKEN_FILE=/private/path/worthly-codex.token -- /absolute/path/server/target/debug/worthly-mcp
```

Set `WORTHLY_MCP_API_PORT` in the MCP client's environment if the backend listens on a port other than `8081` on `127.0.0.1`. Keep the provisioning and MySQL credentials with the backend operator.

On another machine, set `WORTHLY_MCP_API_ORIGIN` to the private HTTPS origin that proxies `/agent`. Specify the scheme, hostname and optional port. Restrict the proxy route to authorized clients and keep the API listener on loopback. The portfolio token is still required. For a private certificate authority, set `WORTHLY_MCP_API_CA_FILE` to its PEM certificate to trust that CA for this connection. The HTTPS origin takes precedence over `WORTHLY_MCP_API_PORT`.

| Tool | Purpose |
| --- | --- |
| `list_platforms` | Find account IDs and see whether each is active. Inactive platforms can still receive historical valuations. |
| `change_platforms` | Add or edit a platform, delete an unused platform, or reset to the built-in or supplied list and deactivate others. |
| `list_snapshot_dates` | Find recorded dates in an optional range. Pass `next_before` as `before` to continue. |
| `get_status` | Read a date's native balances, invested amounts, manual rates, snapshot ID, and revision. |
| `save_status` | Save an explicit current or historical date. Pass the revision from `get_status` when changing an existing snapshot. |
| `replace_snapshot` | Replace all valuations and rates for the supplied snapshot ID and revision. The replacement can use a different date. |
| `delete_snapshot` | Delete the snapshot with the supplied ID and revision. |
| `get_portfolio_overview` | Read CZK net-worth history, latest invested and current values, and platform allocation. |
| `compare_snapshots` | Compare two saved dates in CZK, including platform contribution, FX, recorded cash flows, and reconciled adjusted change. |
| `record_dividends` | Append up to 100 dividend payments in one transaction. |
| `list_dividends` | Read raw payments newest first, optionally by date range and account. Pass `next_before` as `before` with the same filters to continue. |
| `get_dividend_summary` | Read the CZK dividend chart totals, timeline, top tickers, and missing-rate counts. |
| `record_cash_flows` | Append up to 500 signed deposits or withdrawals in one transaction. |
| `list_cash_flows` | Read deposits and withdrawals between two snapshot dates, including their saved timing and any uncertainty at those dates. |
| `update_cash_flow_timing` | Change the saved timing of one existing cash flow by source ID and expected current timing. |
| `list_earnings` | Read monthly payroll records newest first, including each record's ID and revision. |
| `create_earnings` | Add one payroll record for a month and currency. |
| `replace_earnings` | Replace a complete payroll record using its ID and current revision. |

Supply amounts and rates as decimal strings. A valuation is matched by account ID and currency. Omitted values and exchange-rate pairs keep their stored values. A newly added valuation can leave one of its amounts unknown. If an existing snapshot changed since you read it, fetch the new revision and reconcile before saving. Repeating a save whose supplied values are already present returns the current revision without rewriting the snapshot.

Payroll tools use the same records as the **Earnings** page. Set `period` to the first day of the payroll month in `YYYY-MM-DD` and use the original currency (CZK, EUR, or USD). Use decimal strings for amounts, including `"0"` for known zero. Omit unknown amounts or set them to `null`. Creation rejects an existing month and currency. To edit, pass the `id` and current `revision` from `list_earnings` with the full replacement `entry`. Omitted amounts become unknown. Creation and replacement require a write credential.

For each dividend, pass the payment date, ticker, account ID from `list_platforms`, gross amount, and payment currency. Use exact decimal strings and the original currency codes for both amount and withholding. Omit both tax fields when withholding is unknown. To record known zero withholding, supply `"0"` and its currency.

Use a stable `source_id` per account, such as a broker transaction ID or a stable identifier assigned to an imported row. Two payments with the same details can have different source IDs. An exact replay counts as already recorded. Reusing an ID with different details rejects the entire batch.

The loopback agent API records up to 500 cash flows per transaction with `POST /agent/cash-flows`. The JSON object contains a `cash_flows` array with `source_id`, `account_id`, `date`, `currency`, and `amount` per entry. Give each source entry a stable ID unique within the portfolio. Use positive decimal strings for deposits and negative strings for withdrawals. An exact replay leaves existing records in place. A conflict rejects the batch.

`GET /agent/cash-flows?from=YYYY-MM-DD&through=YYYY-MM-DD` lists activity effective after the opening snapshot and through the closing snapshot. Each row includes its saved `snapshot_timing` and an `uncertain_boundary` flag when same-day inclusion is unknown at either end of the comparison. When recording a flow, `snapshot_timing` defaults to `same_day`. Use `next_day` if a same-day snapshot excluded the transaction. Use `unknown` when its inclusion in a same-day snapshot is unclear.

To correct a saved flow, call `update_cash_flow_timing` or send `PUT /agent/cash-flows/timing` with its `source_id`, the `expected_snapshot_timing` from the last read, and the desired `snapshot_timing`. The update requires a write credential and preserves the original transaction date, amount, currency, account, and source ID. If the desired timing is already saved, the response is `{"changed":false}`. If the saved timing differs from both the expected and desired values, read it again before retrying.

For each platform and native currency, Worthly rolls invested amounts forward from the last saved starting amount using effective deposits and withdrawals. The first saved amount and each later amount that differs from the previous saved amount establish a starting point at the close of their snapshot dates. Repeated saved amounts and blank entries can use the ledger calculation when there is cash-flow history for the same platform and currency. A snapshot with no saved starting amount or unresolved timing can have an unavailable invested amount. The dashboard uses the calculated amounts for holdings, gain or loss, and snapshot comparisons. In `get_status`, `valuations` carries saved data for editing. `invested_from_cash_flows` lists the calculated amounts or reports null when a calculation is blocked.

Dividend charts use each payment date to report gross totals in CZK. The backend first checks the portfolio's saved rates for that date. It caches the public ECB reference history for other conversions and uses the latest common observation on or before the payment date, up to seven days earlier. The ECB download uses a fixed public URL. Chart totals flag payments whose rate is unavailable.

## Import Trading 212 dividends

Sign in and open **Dividends → Import from Trading 212**. Select the destination platform and enter an API key with dividend history access. Add the API secret if Trading 212 issued one. For a demo account, select **Demo account** and use a separate Worthly platform.

Select **Preview dividends** to start a fetch. Worthly shows pages read and waits for the broker's rate limit to reset when necessary. You can reopen **Dividends** in the same session to check progress. The optional dates are inclusive. Worthly matches existing payments for the same platform using payment date, ticker, and gross amount in the same currency. It can compare two-decimal ODS amounts to appropriately rounded broker amounts. Each saved row can match one Trading 212 payment.

For possible duplicates, choose a saved payment to match or explicitly import the broker payment separately. Worthly skips unresolved rows and remembers confirmed matches without changing the saved payment or its withholding. Select **Import payments** or **Save matches** to commit the reviewed changes in one transaction. New payments appear in the dividend ledger and charts.

Select **Remember this connection** to save the credentials for the selected platform and environment. Use **Refetch dividends** for subsequent previews and **Forget connection** to remove the saved credentials. A refetch starts only when requested. The browser clears the credential fields after submitting them and never receives saved credential values from the backend.

For saved connections, generate a random 32-byte encryption key on the server and keep the resulting private file separate from MySQL backups. Use a new path when generating it, then set `WORTHLY_TRADING212_KEY_FILE` for the backend and restart the service. Back up the key separately to recover saved connections after a server move.

```sh
(umask 077; set -C; openssl rand -hex 32 > /private/path/worthly-trading212.key)
```

The Worthly backend calls the [Trading 212 paid dividends endpoint](https://docs.trading212.com/api/historical-events/dividends). A completed preview is available in your browser session for ten minutes. Worthly calculates gross from the per-share amount and quantity in the instrument currency, retains the broker's payment date, and leaves withholding unknown. Broker references make repeated imports safe.

## Upgrade and recover

For cash-flow timing edits, existing installations need the column-level `UPDATE (effective_on, boundary_known)` grant shown above for their runtime account. This change uses the existing cash-flow table. Update the API and rebuild or replace the `worthly-mcp` executable used by each client to expose the new tool.

Take a verified backup before applying new migrations and keep application writes paused until they succeed. The command applies pending versions and checks previously applied migrations against their recorded checksums. Add a new migration for a schema change.

MySQL commits schema statements separately from SQLx's success marker. An interruption can leave an applied table creation with a failed marker in `_sqlx_migrations`. Each initial migration creates one table, so its effects can be inspected independently. [MySQL atomic DDL](https://dev.mysql.com/doc/refman/8.4/en/atomic-ddl.html)

If migration reports a failed version, keep the application stopped. Use an administrator to inspect that version's SQL, the failed row, and the actual table definitions. For an initial table-creation migration, move the schema back to its pre-migration state. If the table was newly created and you have verified it is empty and has no dependent objects, remove that table. If the table contains data, dependencies exist, or the pre-migration state is uncertain, restore the verified pre-upgrade backup. Once the schema is back in its pre-migration state, remove only that version's unsuccessful metadata row if it still exists and rerun the migration command. Verify migration success before resuming the app.

## Integration checks

Use a disposable MySQL 8.4 instance with three empty databases named `worthly_test`, `worthly_mcp_test`, and `worthly_upgrade_test`. Apply the migrations and runtime grants above to `worthly_test` and `worthly_mcp_test`. Create the two migration grants for `worthly_upgrade_test` and leave it empty so the test can exercise an upgrade. Point the variables below at protected URL files using the corresponding accounts and database names.

| Variable | Account | Database |
| --- | --- | --- |
| `WORTHLY_TEST_ADMIN_URL_FILE` | Test administrator for synthetic fixtures | `worthly_test` |
| `WORTHLY_TEST_APP_URL_FILE` | Runtime account | `worthly_test` |
| `WORTHLY_TEST_UPGRADE_ADMIN_URL_FILE` | Test administrator for upgrade fixtures | `worthly_upgrade_test` |
| `WORTHLY_TEST_UPGRADE_MIGRATION_URL_FILE` | Migration account | `worthly_upgrade_test` |
| `WORTHLY_TEST_MCP_ADMIN_URL_FILE` | Test administrator for synthetic owners and credentials | `worthly_mcp_test` |
| `WORTHLY_TEST_MCP_APP_URL_FILE` | Runtime account | `worthly_mcp_test` |

```sh
cargo test --locked --manifest-path server/Cargo.toml --test mysql -- --ignored
```
