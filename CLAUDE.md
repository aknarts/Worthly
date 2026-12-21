# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

**Worthly** is a Rust Yew WebAssembly application for tracking personal net worth across multiple investment platforms. It's designed to be deployed as a static site on GitHub Pages with data stored via Google Sheets API (no backend server).

## Current Status

This is a **pre-implementation** project. The codebase currently contains:
- `PROJECT.md` - Complete project specification, data models, and implementation plan
- `portfolio-data.json` - Private seed data extracted from existing ODS spreadsheet (gitignored)
- No Rust code yet - awaiting initial project scaffolding

## Architecture (Planned)

### Technology Stack
- **Frontend**: Rust + Yew (WebAssembly framework)
- **Build Tool**: Trunk (WASM bundler)
- **Data Storage**: Google Sheets API (OAuth 2.0 client-side authentication)
- **Deployment**: GitHub Pages (static site)

### Data Flow
```
Browser (Yew WASM) <-> Google Sheets API <-> User's Google Sheet
```

### Core Data Entities
See `PROJECT.md` for detailed Rust struct definitions. Key entities:
- `PortfolioSnapshot` - Monthly aggregated net worth per platform
- `PlatformStatus` - Detailed platform entries with multi-currency normalization
- `StockHolding` - Individual stock positions (ESPP/RSU tracking)
- `Dividend` - Dividend payment transactions
- `ExchangeRate` - Historical currency conversion rates
- `IncomeRecord` - Monthly salary and saving rate tracking

### Project Structure (To Be Created)
```
src/
  components/     # Yew components (Dashboard, Charts, Forms)
  models/         # Data models matching PROJECT.md structs
  services/       # Google Sheets API client, OAuth handler
  utils/          # Currency conversion, date helpers
  app.rs          # Main app component
  main.rs         # Entry point
```

## Development Commands (Once Initialized)

### Setup
```bash
# Install Trunk
cargo install trunk

# Install wasm32 target
rustup target add wasm32-unknown-unknown
```

### Development Workflow

**IMPORTANT for Agents:**
- User runs `trunk serve` manually in background to monitor development
- Agents should ONLY use `trunk build` (never `trunk serve`) to avoid blocking execution
- Always run `cargo fmt` before any commit
- Write tests for all testable logic (especially data models, utilities, currency conversion)

```bash
# Format code (MANDATORY before commits)
cargo fmt

# Check formatting without modifying
cargo fmt --check

# Build for development (agents use this)
trunk build

# Build for production
trunk build --release

# Build and optimize WASM
trunk build --release && wasm-opt -Oz -o dist/app_bg.wasm dist/app_bg.wasm
```

### Testing

Write tests for all testable logic:
- Data model conversions and validations
- Currency conversion calculations
- Date parsing and formatting
- Google Sheets data serialization/deserialization
- Utility functions

```bash
# Run all tests
cargo test

# Run specific test
cargo test test_name

# Run tests in specific module
cargo test module_name::

# Run tests with output
cargo test -- --nocapture
```

### Pre-commit Hook
A pre-commit hook is installed in `.git/hooks/pre-commit` that automatically:
1. Runs `cargo fmt --check` to verify formatting
2. Runs `cargo test` to verify all tests pass
3. Blocks the commit if either check fails

The hook gracefully skips checks if the project hasn't been initialized yet (no `Cargo.toml`).

## Key Implementation Notes

### Private Data Handling
- All financial data files are gitignored (`.ods`, `portfolio-data.json`)
- Never commit actual investment data
- Use `portfolio-data.json` for local development/testing only

### Google Sheets Integration
- OAuth 2.0 with PKCE flow (no backend client secret)
- Tokens stored in browser localStorage (consider encryption)
- Required scope: `https://www.googleapis.com/auth/spreadsheets`
- Sheet structure mirrors 9 original ODS sheets (Overview, Status, Dividends, Stock, Input_Money, Types, Exchange, Earnings, Dividend_Data)

### Currency Handling
- Use `rust_decimal` crate for precise financial calculations (never f64)
- Primary currency: CZK, with USD/EUR support
- Exchange rates stored in Google Sheets, cached in browser
- All monetary values normalized to multiple currencies for cross-platform totals

### Multi-Platform Support
The user tracks 17+ investment platforms (Morgan&Stanley, Bitstamp, Trading 212, etc.) across different asset types:
- Stock (ESPP/RSU/regular)
- Crypto
- Real estate crowdfunding
- Pension funds
- Savings accounts

### Data Model Priority
When implementing features, refer to the detailed Rust struct definitions in `PROJECT.md` Section "Data Model". These are derived from 10+ years of real-world usage and should be preserved.

### Phased Implementation
Follow the 3-phase approach in `PROJECT.md`:
1. **Phase 1 (MVP)**: Auth, Dashboard, Historical charts, Basic data entry
2. **Phase 2**: Dividends, Stock portfolio, Performance analytics, Income tracking
3. **Phase 3**: Goals, Export/Import, Reporting, Mobile PWA

## Debugging

### WASM-Specific Issues
- Use `console_error_panic_hook` for better panic messages in browser console
- Use `web_sys::console::log_1()` for debug logging from Rust
- Check browser DevTools → Network for API call failures
- Check browser DevTools → Console for WASM panics

### OAuth Issues
- Verify redirect URI matches Google Console configuration exactly
- Check token expiry - implement automatic refresh
- Test in incognito to verify fresh auth flow

## References

- **PROJECT.md** - Primary source of truth for requirements, data models, and implementation plan
- **portfolio-data.json** (local only) - Real data structure for testing
- Yew documentation: https://yew.rs
- Google Sheets API: https://developers.google.com/sheets/api
