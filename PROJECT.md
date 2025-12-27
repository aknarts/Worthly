# Worthly - Net Worth Tracking Application

## Project Overview

A Rust Yew WebAssembly application for tracking personal net worth across multiple investment platforms, deployed as a GitHub Pages static site.

**Goal**: Replace monthly Google Sheets manual tracking with an interactive web application that provides better visualization and easier data entry.

## Current State

### Existing Data Structure (from Investment.ods)

The user currently maintains a comprehensive ODS spreadsheet with 9 sheets:

1. **Overview Sheet**: Monthly aggregated view
   - Date-based snapshots (monthly)
   - Per-service breakdown (Morgan&Stanley, Ceska Sporitelna, Bitstamp, Conseq Horizon, Estateguru, Trading 212, Conseq Invest, Moneta, Investown, fio)
   - Amounts in multiple currencies (CZK, USD, EUR)
   - Shows: Invested amount (IN) and Current value (CUR) for each currency

2. **Status Sheet**: Detailed monthly snapshots per platform
   - Date, Service, Invested, Value, Cash, Currency
   - Separate tracking of USD IN/CUR and EUR IN/CUR for multi-currency normalization

3. **Dividend Sheet**: Dividend income tracking
   - Aggregated by year-month
   - Historical data from 2018

4. **Stock Sheet**: Individual stock holdings
   - Date, Platform, Stock ticker, Amount, Purchase Price, Currency
   - Type (ESPP, RSU, DROP), Market, Current Price, Current Value
   - Primarily CSCO stock from Morgan&Stanley

5. **Input Money Sheet**: Historical deposits
   - Date, Platform, Amount
   - Tracks all money added to investment accounts since 2012

6. **Types Sheet**: Platform categorization
   - Maps each service to investment type (Stock, Crypto, Realestate, Pension, Funds, Saving)

7. **Exchange Sheet**: Currency exchange rates
   - Date-based exchange rates for CZK/EUR/USD pairs
   - Historical rates for accurate value calculations

8. **Earnings Sheet**: Monthly income tracking
   - Salary, ESPP contributions, Pension contributions, Investment amounts, Mortgage
   - Calculated saving rates (with and without mortgage)
   - Shows spending behavior trends

9. **Dividend Data Sheet**: Detailed dividend transactions
   - Individual dividend payments per stock
   - Ticker, Amount, Currency, Tax, Tax Currency, Platform, Date

### Investment Platforms Currently Tracked

1. **Morgan&Stanley** - Stock (ESPP/RSU) - USD
2. **Ceska Sporitelna** - Pension - CZK/EUR
3. **Bitstamp** - Crypto - USD/EUR
4. **Conseq Horizon** - Pension - CZK
5. **Conseq Invest** - Funds - CZK
6. **Estateguru** - Realestate - EUR
7. **Trading 212** - Stock - USD/EUR
8. **Moneta** - Saving - CZK
9. **Investown** - Realestate - CZK
10. **fio** - Stock - CZK
11. **Allianz** - Pension - CZK (historical)
12. **KB** - Funds - CZK (historical)
13. **Portu** - Funds - CZK (historical)
14. **etoro** - Stock - USD (historical)
15. **Fondee** - Stock - CZK (historical)
16. **Fintown** - Realestate - CZK (historical)
17. **Etrade** - Stock - USD (historical)

## Technical Stack

### Frontend
- **Framework**: Rust + Yew (WebAssembly)
- **Deployment**: GitHub Pages (static site)
- **Build**: Trunk (Rust WASM bundler)

### Data Storage
- **Primary Storage**: Google Sheets API
- **Authentication**: OAuth 2.0 (client-side)
- **Rationale**:
  - Cross-device synchronization
  - Maintains familiar spreadsheet interface for manual edits
  - Built-in version history and backup
  - No backend server required
  - User maintains full data ownership

### Data Flow
```
User Browser (Yew WASM)
    ↕ (OAuth 2.0)
Google Sheets API
    ↕
User's Google Sheet (data storage)
```

## Data Model

### Core Entities

#### 1. Portfolio Snapshot
```rust
struct PortfolioSnapshot {
    date: NaiveDate,
    entries: Vec<PlatformEntry>,
    total_czk: Decimal,
    total_usd: Decimal,
    total_eur: Decimal,
}

struct PlatformEntry {
    platform: String,
    invested_czk: Decimal,
    current_value_czk: Decimal,
    invested_usd: Option<Decimal>,
    current_value_usd: Option<Decimal>,
    invested_eur: Option<Decimal>,
    current_value_eur: Option<Decimal>,
}
```

#### 2. Platform Status Detail
```rust
struct PlatformStatus {
    date: NaiveDate,
    platform: String,
    invested: Decimal,
    value: Decimal,
    cash: Decimal,
    currency: Currency,
    // Normalized values
    usd_in: Decimal,
    usd_cur: Decimal,
    eur_in: Decimal,
    eur_cur: Decimal,
}
```

#### 3. Stock Holding
```rust
struct StockHolding {
    date: NaiveDate,
    platform: String,
    ticker: String,
    amount: Decimal,
    purchase_price: Decimal,
    currency: Currency,
    holding_type: StockType, // ESPP, RSU, DROP, Regular
    market: String, // NASDAQ, NYSE, etc.
    current_price: Option<Decimal>,
}

enum StockType {
    ESPP,
    RSU,
    DROP,
    Regular,
}
```

#### 4. Dividend Payment
```rust
struct Dividend {
    date: NaiveDate,
    ticker: String,
    amount: Decimal,
    currency: Currency,
    tax: Decimal,
    tax_currency: Currency,
    platform: String,
}
```

#### 5. Deposit Transaction
```rust
struct Deposit {
    date: NaiveDate,
    platform: String,
    amount: Decimal,
    currency: Currency,
}
```

#### 6. Income Record
```rust
struct IncomeRecord {
    date: NaiveDate,
    salary: Decimal,
    espp_contribution: Decimal,
    pension_contribution: Decimal,
    investment_amount: Decimal,
    mortgage_payment: Decimal,
    saving_rate: Decimal,
    saving_rate_with_mortgage: Decimal,
}
```

#### 7. Exchange Rate
```rust
struct ExchangeRate {
    date: NaiveDate,
    from_currency: Currency,
    to_currency: Currency,
    rate: Decimal,
}

enum Currency {
    CZK,
    USD,
    EUR,
}
```

#### 8. Platform Configuration
```rust
struct PlatformConfig {
    name: String,
    asset_type: AssetType,
    active: bool,
}

enum AssetType {
    Stock,
    Crypto,
    Realestate,
    Pension,
    Funds,
    Saving,
}
```

## Feature Requirements

### Phase 1: Core Functionality (MVP)
1. **Authentication**
   - Google OAuth 2.0 login
   - Secure token storage in browser
   - Token refresh handling

2. **Dashboard View**
   - Current net worth (total across all platforms)
   - Breakdown by platform
   - Breakdown by asset type
   - Multi-currency display (CZK primary, with USD/EUR)
   - Gain/Loss indicators (absolute and percentage)

3. **Historical View**
   - Line chart of net worth over time
   - Selectable time ranges (1M, 3M, 6M, 1Y, YTD, ALL)
   - Stacked area chart by asset type or platform

4. **Data Entry**
   - Add monthly snapshot
   - Form with fields for each platform
   - Auto-fill previous month's values as defaults
   - Currency conversion using stored exchange rates

5. **Platform Management**
   - List of all platforms
   - Add/remove platforms
   - Mark platforms as active/inactive
   - Assign asset types

### Phase 2: Enhanced Features
1. **Dividend Tracking**
   - Dividend income history
   - Annual dividend summary
   - Dividend yield calculations

2. **Stock Portfolio**
   - Individual stock holdings view
   - Unrealized gains/losses per position
   - Cost basis tracking

3. **Performance Analytics**
   - ROI calculations
   - Time-weighted returns
   - Money-weighted returns (IRR)
   - Comparison to benchmarks (optional)

4. **Income Tracking**
   - Monthly income entries
   - Saving rate calculations
   - Spending trends

5. **Exchange Rate Management**
   - Manual exchange rate entry
   - Historical rate lookup
   - Auto-fetch from API (optional, if free tier available)

### Phase 3: Advanced Features
1. **Goal Tracking**
   - Set financial goals
   - Progress visualization
   - Projection calculations

2. **Export/Import**
   - Export to CSV/Excel
   - Import from CSV
   - Backup/restore functionality

3. **Reporting**
   - Monthly summary reports
   - Annual tax reports
   - Custom date range reports

4. **Mobile Optimization**
   - Responsive design
   - Touch-friendly interface
   - PWA support (offline viewing)

## UI/UX Considerations

### Design Principles
- Clean, minimal interface
- Focus on data visualization
- Fast loading (WASM performance)
- Responsive (desktop and mobile)

### Color Scheme
- Green for gains/positive values
- Red for losses/negative values
- Neutral colors for navigation
- High contrast for accessibility

### Key Views
1. **Dashboard** (landing page)
   - Summary cards (total net worth, monthly change, YTD change)
   - Main chart (net worth over time)
   - Platform breakdown table

2. **Platforms** (detailed view)
   - Table with all platforms
   - Filters by asset type, active status
   - Drill-down to individual platform history

3. **Entry Form** (data input)
   - Multi-step wizard or single form
   - Validation and error handling
   - Success confirmation

4. **Analytics** (reports and charts)
   - Various chart types
   - Customizable date ranges
   - Export options

## Implementation Plan

### Setup
1. Initialize Rust Yew project with Trunk
2. Set up GitHub Pages deployment
3. Configure Google Sheets API project
4. Implement OAuth 2.0 flow

### Core Development
1. Create data models (structs)
2. Implement Google Sheets API client
3. Build authentication flow
4. Create main dashboard layout
5. Implement data fetching and caching
6. Build chart components (using charting library)
7. Create data entry forms
8. Implement CRUD operations to Google Sheets

### Testing & Refinement
1. Import existing ODS data to Google Sheets
2. Test with real data
3. Optimize performance
4. Add error handling
5. Improve UX based on usage

### Deployment
1. Build for production
2. Deploy to GitHub Pages
3. Configure custom domain (optional)

## Google Sheets API Integration

### Sheet Structure
The Google Sheet should mirror the ODS structure with these sheets:
- `Overview` - Monthly aggregated snapshots
- `Status` - Detailed platform status entries
- `Dividends` - Dividend income aggregated
- `Dividend_Data` - Individual dividend transactions
- `Stock` - Stock holdings
- `Input_Money` - Deposit history
- `Types` - Platform configurations
- `Exchange` - Exchange rates
- `Earnings` - Income tracking

### API Operations Needed
- `spreadsheets.values.get` - Read data from sheets
- `spreadsheets.values.append` - Add new rows
- `spreadsheets.values.update` - Update existing rows
- `spreadsheets.get` - Get sheet metadata

### Authentication Flow
1. User clicks "Connect to Google Sheets"
2. Redirect to Google OAuth consent screen
3. User grants permissions (read/write to Sheets)
4. Receive authorization code
5. Exchange for access token + refresh token
6. Store tokens in browser (localStorage with encryption)
7. Use access token for API calls
8. Refresh token when expired

### Required OAuth Scopes
- `https://www.googleapis.com/auth/spreadsheets` - Read and write spreadsheets

## Technical Challenges & Solutions

### Challenge 1: WASM Bundle Size
- **Issue**: Large WASM bundle affects initial load time
- **Solution**:
  - Use `wasm-opt` for optimization
  - Lazy load heavy components
  - Consider code splitting

### Challenge 2: OAuth in Static Site
- **Issue**: No backend to store client secret
- **Solution**:
  - Use OAuth 2.0 implicit flow or PKCE
  - Client-side token management
  - Tokens stored in localStorage (encrypted)

### Challenge 3: Currency Conversion
- **Issue**: Need historical exchange rates for accurate calculations
- **Solution**:
  - Store historical rates in Google Sheets
  - Manual entry or periodic API fetch
  - Cache rates in browser for performance

### Challenge 4: Data Validation
- **Issue**: User may enter invalid data in Google Sheets directly
- **Solution**:
  - Validate data when fetching from API
  - Show warnings for inconsistencies
  - Provide data repair tools in UI

### Challenge 5: Offline Access
- **Issue**: App requires internet for Google Sheets API
- **Solution**:
  - Implement service worker for offline viewing
  - Cache last fetched data in IndexedDB
  - Show "offline" indicator
  - Queue writes when offline, sync when online

## Dependencies (Preliminary)

### Rust Crates
- `yew` - Frontend framework
- `trunk` - Build tool
- `wasm-bindgen` - JS interop
- `web-sys` - Web APIs
- `gloo` - Web utilities for Yew
- `serde` / `serde_json` - Serialization
- `chrono` - Date/time handling
- `rust_decimal` - Precise decimal arithmetic
- `reqwest` - HTTP client (with WASM support)
- `oauth2` - OAuth 2.0 client (or custom implementation)
- `plotters` or `charming` - Charting (WASM-compatible)

### JavaScript Libraries (via npm)
- Chart.js or similar (if pure Rust charting insufficient)
- Google API client library (optional, can use direct REST calls)

## Success Criteria

1. Successfully authenticate with Google account
2. Read existing portfolio data from Google Sheets
3. Display current net worth on dashboard
4. Show historical net worth chart
5. Add new monthly snapshot via form
6. Data persists to Google Sheets
7. Works on mobile and desktop browsers
8. Loads in < 3 seconds on decent connection

## Future Considerations

- Multi-user support (family accounts)
- Sharing/export for financial advisors
- API integration for automatic data import (broker APIs)
- AI-powered insights and recommendations
- Tax optimization suggestions
- Asset allocation rebalancing alerts

## Notes

- User is comfortable with OAuth setup process
- User has experience with Rust and web development
- Privacy is important - data stays in user's Google account
- UI should be "nicer" than spreadsheet - focus on visualization
- Cross-device access is essential requirement
