# Worthly

Worthly is a personal net worth tracker built with Rust, Yew, and WebAssembly. It turns periodic portfolio updates into a history of how your investments and savings change over time.

- Record dated snapshots of invested amounts and current values across platforms.
- View net worth over time, gains and losses, and how the latest snapshot is distributed across platforms.
- Track values in CZK, EUR, and USD. Worthly can look up exchange rates for a snapshot date, and you can enter rates manually when a lookup fails.

When signed in, Worthly saves snapshots and platform settings to your MySQL portfolio. Choose **Use browser storage** on the sign-in screen to work with the data stored in your current browser profile and app address. Switching modes leaves existing browser data in place.

## Run locally

From the application checkout, install Rust with `rustup`, then run:

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
trunk serve
```

Open <http://127.0.0.1:8080/>. To sign in, follow the [database and API setup](server/README.md). Trunk forwards API requests to the local backend. Use **Platforms** to set up the accounts you track and **Add Snapshot** to record their values. In server mode, enter historical exchange rates manually when needed. Leave amounts blank when they are unknown. The dashboard marks totals that require missing amounts or rates as unavailable.

The dashboard shows closing net worth in CZK, USD, and EUR using rates saved with the closing snapshot. **Primary currency** defaults to CZK and controls the dashboard’s snapshot charts and comparisons as well as the totals on **Snapshots**. Worthly saves this preference in your browser.

If your checkout already has a compiled `dist/` directory, you can preview it without building:

```sh
python3 -m http.server 8080 --bind 127.0.0.1 --directory dist
```

Open the same address and navigate from the dashboard. For a static deployment, serve the build at the site root and route direct requests for app pages such as `/platforms` to `index.html`. The build includes Bootstrap CSS. The dashboard loads Chart.js from a CDN when needed and provides data tables while charts load or if they are unavailable.

## MySQL persistence

The backend crate lives in `server/`. See the [database setup and migration guide](server/README.md) for MySQL 8.4 setup, account provisioning, permissions, and recovery.

Use the [local MCP server](server/README.md#local-mcp-access) to read and update snapshots and record dividend payments from Codex or another desktop MCP client. Open **Dividends** after signing in to see payment dates, tickers, platforms, amounts, and withholding in their original currencies. The charts combine gross payments in CZK using historical rates. Worthly uses your saved exchange rates for the payment date when available and fills gaps with ECB reference rates. The charts identify payments with unavailable rates.

Use **Dividends → Import from Trading 212** to enter a broker API key, preview history, and add payments to the ledger. [Trading 212 import guide](server/README.md#import-trading-212-dividends)

Open **Earnings** after signing in to add or edit a payroll month in its original currency. Use zero for known zero amounts and leave unknown amounts blank. Switch between the latest 12 calendar months and a calendar year to see monthly history, contribution averages, and savings rates with and without mortgage principal. The savings rates use net pay and include net ESPP, employee and employer pensions, and other investments.

Enter annual weekdays, weekday holidays, and planned days off in **Contractor assumptions** to compare pre-tax employment compensation per billable day. The estimate annualizes the selected months with gross pay, includes entered employer benefits, and marks missing benefit coverage. An ESPP discount can estimate the benefit when the amount spent on shares is available. The **Dashboard** shows the **Monthly pay** chart and earnings summary with currency and period filters.

## License

[MIT](LICENSE)
