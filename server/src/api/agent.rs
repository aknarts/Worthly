use axum::{
    extract::{DefaultBodyLimit, Query, Request, State},
    http::{header, HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use sqlx::{MySql, MySqlPool, Transaction};
use std::collections::HashSet;

use super::{
    amount, analytics, cash_flows, dividend_summary, dividends, earnings, invalid, invested,
    parse_date, portfolio, positive_id, private_response, ApiError, AppState,
};
use crate::{
    agent::{
        token_digest, CashFlowInvestedAmount, Completed, DateRange, Dates, EarningsRecords,
        PlatformChange, Platforms, RateInput, ReplaceEarnings, ReplaceSnapshot, SaveStatus, Saved,
        SnapshotDate, SnapshotGuard, Status, ValuationInput,
    },
    analytics::{PortfolioOverview, SnapshotComparison},
    cash_flows::{
        CashFlowPeriod, CashFlowRange, RecordCashFlows, RecordedCashFlows, UpdateCashFlowTiming,
        UpdatedCashFlowTiming,
    },
    dividends::{DividendPage, DividendQuery, DividendSummary, RecordDividends, RecordedDividends},
    portfolio::earnings::{EarningsEntry, EarningsRecord},
    snapshots::{
        self, Currency, ExchangeRate, SnapshotData, SnapshotError, SnapshotVersion, Valuation,
    },
};

const DATE_PAGE: usize = 100;

pub(super) fn router(state: AppState) -> Router {
    Router::new()
        .route("/platforms", get(platforms).post(change_platforms))
        .route("/snapshot-dates", get(snapshot_dates))
        .route("/overview", get(get_overview))
        .route("/comparison", get(compare_snapshots))
        .route("/status", get(get_status).post(save_status))
        .route(
            "/snapshots",
            axum::routing::put(replace_snapshot)
                .delete(delete_snapshot)
                .layer(DefaultBodyLimit::max(128 * 1024)),
        )
        .route("/dividends/summary", get(get_dividend_summary))
        .route(
            "/earnings",
            get(list_earnings)
                .post(create_earnings)
                .put(replace_earnings),
        )
        .route(
            "/cash-flows",
            get(list_cash_flows)
                .post(record_cash_flows)
                .layer(DefaultBodyLimit::max(512 * 1024)),
        )
        .route(
            "/cash-flows/timing",
            axum::routing::put(update_cash_flow_timing),
        )
        .route(
            "/dividends",
            get(list_dividends)
                .post(record_dividends)
                .layer(DefaultBodyLimit::max(512 * 1024)),
        )
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(middleware::from_fn(local_requests))
        .with_state(state)
}

async fn local_requests(request: Request, next: Next) -> Response {
    let response = if request.headers().contains_key(header::ORIGIN) {
        ApiError::new(
            StatusCode::FORBIDDEN,
            "Agent access is available to local processes.",
        )
        .into_response()
    } else {
        next.run(request).await
    };
    private_response(response)
}

async fn authorize(
    pool: &MySqlPool,
    headers: &HeaderMap,
    writing: bool,
) -> Result<(Transaction<'static, MySql>, u64), ApiError> {
    let invalid = || {
        ApiError::new(
            StatusCode::UNAUTHORIZED,
            "Missing, expired, or revoked agent credential.",
        )
    };
    let digest = headers
        .get(header::AUTHORIZATION)
        .and_then(|header| header.to_str().ok())
        .and_then(|header| header.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .and_then(|(_, token)| token_digest(token))
        .ok_or_else(invalid)?;
    let mut tx = pool.begin().await?;
    let (portfolio_id, can_write): (u64, bool) = sqlx::query_as(
        "SELECT a.portfolio_id, a.can_write FROM agent_credentials a
         JOIN portfolios p ON p.id = a.portfolio_id AND p.owner_user_id = a.user_id
         JOIN portfolio_memberships m ON m.portfolio_id = p.id AND m.user_id = a.user_id
         WHERE a.token_hash = ? AND a.revoked_at IS NULL AND a.expires_at > UTC_TIMESTAMP() FOR SHARE",
    )
    .bind(&digest[..])
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(invalid)?;
    if writing && !can_write {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "This agent credential has read access only.",
        ));
    }
    Ok((tx, portfolio_id))
}

async fn platforms(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Platforms>, ApiError> {
    let (mut tx, portfolio_id) = authorize(&state.pool, &headers, false).await?;
    let platforms = sqlx::query_as(
        "SELECT CAST(id AS CHAR) AS account_id, name, asset_type, active FROM tracked_accounts
         WHERE portfolio_id = ? ORDER BY name",
    )
    .bind(portfolio_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(Platforms { platforms }))
}

async fn change_platforms(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(change): Json<PlatformChange>,
) -> Result<Json<Completed>, ApiError> {
    let (mut tx, portfolio_id) = authorize(&state.pool, &headers, true).await?;
    portfolio::apply_platform_change(&mut tx, portfolio_id, change).await?;
    tx.commit().await.map_err(write_conflict)?;
    Ok(Json(Completed { success: true }))
}

async fn list_dividends(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<DividendQuery>,
) -> Result<Json<DividendPage>, ApiError> {
    let (mut tx, portfolio_id) = authorize(&state.pool, &headers, false).await?;
    let page = dividends::list(&mut tx, portfolio_id, query).await?;
    tx.commit().await?;
    Ok(Json(page))
}

async fn get_dividend_summary(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<DividendSummary>, ApiError> {
    let (tx, portfolio_id) = authorize(&state.pool, &headers, false).await?;
    Ok(Json(
        dividend_summary::summarize(&state, tx, portfolio_id).await?,
    ))
}

async fn list_earnings(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<EarningsRecords>, ApiError> {
    let (mut tx, portfolio_id) = authorize(&state.pool, &headers, false).await?;
    let records = earnings::list_records(&mut tx, portfolio_id).await?;
    tx.commit().await?;
    Ok(Json(EarningsRecords { records }))
}

async fn create_earnings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(entry): Json<EarningsEntry>,
) -> Result<(StatusCode, Json<EarningsRecord>), ApiError> {
    let (mut tx, portfolio_id) = authorize(&state.pool, &headers, true).await?;
    let record = earnings::create_record(&mut *tx, portfolio_id, entry).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(record)))
}

async fn replace_earnings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ReplaceEarnings>,
) -> Result<Json<EarningsRecord>, ApiError> {
    let (mut tx, portfolio_id) = authorize(&state.pool, &headers, true).await?;
    let record = earnings::replace_record(
        &mut *tx,
        portfolio_id,
        &request.id,
        &request.revision,
        request.entry,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(record))
}

async fn get_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<PortfolioOverview>, ApiError> {
    let (mut tx, portfolio_id) = authorize(&state.pool, &headers, false).await?;
    let result = analytics::overview(&mut tx, portfolio_id).await?;
    tx.commit().await?;
    Ok(Json(result))
}

async fn compare_snapshots(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(range): Query<CashFlowRange>,
) -> Result<Json<SnapshotComparison>, ApiError> {
    let (mut tx, portfolio_id) = authorize(&state.pool, &headers, false).await?;
    let result = analytics::compare(&mut tx, portfolio_id, range).await?;
    tx.commit().await?;
    Ok(Json(result))
}

async fn list_cash_flows(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(range): Query<CashFlowRange>,
) -> Result<Json<CashFlowPeriod>, ApiError> {
    let (mut tx, portfolio_id) = authorize(&state.pool, &headers, false).await?;
    let flows = cash_flows::list(&mut tx, portfolio_id, range).await?;
    tx.commit().await?;
    Ok(Json(flows))
}

async fn record_cash_flows(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<RecordCashFlows>,
) -> Result<Json<RecordedCashFlows>, ApiError> {
    let (tx, portfolio_id) = authorize(&state.pool, &headers, true).await?;
    Ok(Json(cash_flows::record(tx, portfolio_id, request).await?))
}

async fn update_cash_flow_timing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<UpdateCashFlowTiming>,
) -> Result<Json<UpdatedCashFlowTiming>, ApiError> {
    let (tx, portfolio_id) = authorize(&state.pool, &headers, true).await?;
    Ok(Json(
        cash_flows::update_timing(tx, portfolio_id, request).await?,
    ))
}

async fn record_dividends(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<RecordDividends>,
) -> Result<Json<RecordedDividends>, ApiError> {
    let (tx, portfolio_id) = authorize(&state.pool, &headers, true).await?;
    Ok(Json(dividends::record(tx, portfolio_id, request).await?))
}

async fn snapshot_dates(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(range): Query<DateRange>,
) -> Result<Json<Dates>, ApiError> {
    let (mut tx, portfolio_id) = authorize(&state.pool, &headers, false).await?;
    let from = range.from.as_deref().map(parse_date).transpose()?;
    let through = range.through.as_deref().map(parse_date).transpose()?;
    let before = range.before.as_deref().map(parse_date).transpose()?;
    if from.zip(through).is_some_and(|(start, end)| start > end) {
        return Err(invalid("The start date must be on or before the end date."));
    }

    let mut dates: Vec<NaiveDate> = sqlx::query_scalar(
        "SELECT snapshot_date FROM snapshots WHERE portfolio_id = ?
         AND (? IS NULL OR snapshot_date >= ?)
         AND (? IS NULL OR snapshot_date <= ?)
         AND (? IS NULL OR snapshot_date < ?)
         ORDER BY snapshot_date DESC LIMIT ?",
    )
    .bind(portfolio_id)
    .bind(from)
    .bind(from)
    .bind(through)
    .bind(through)
    .bind(before)
    .bind(before)
    .bind((DATE_PAGE + 1) as u32)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let next_before = dates
        .get(DATE_PAGE)
        .map(|_| dates[DATE_PAGE - 1].to_string());
    dates.truncate(DATE_PAGE);
    Ok(Json(Dates {
        dates: dates.into_iter().map(|date| date.to_string()).collect(),
        next_before,
    }))
}

async fn get_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(request): Query<SnapshotDate>,
) -> Result<Json<Status>, ApiError> {
    let (mut tx, portfolio_id) = authorize(&state.pool, &headers, false).await?;
    let date = parse_date(&request.date)?;
    let row: Option<(u64, u64)> = sqlx::query_as(
        "SELECT id, revision FROM snapshots WHERE portfolio_id = ? AND snapshot_date = ? FOR SHARE",
    )
    .bind(portfolio_id)
    .bind(date)
    .fetch_optional(&mut *tx)
    .await?;
    let mut status = Status {
        date: date.to_string(),
        id: None,
        revision: None,
        valuations: Vec::new(),
        invested_from_cash_flows: Vec::new(),
        exchange_rates: Vec::new(),
    };
    if let Some((id, revision)) = row {
        let data = snapshots::read_details(&mut tx, id, date).await?;
        let invested = invested::load(&mut tx, portfolio_id, Some(date)).await?;
        status.id = Some(id.to_string());
        status.revision = Some(revision.to_string());
        status.invested_from_cash_flows = data
            .valuations
            .iter()
            .filter_map(|value| {
                let calculated = invested.get(&(date, value.account_id, value.currency))?;
                Some(CashFlowInvestedAmount {
                    account_id: value.account_id.to_string(),
                    currency: value.currency.code().into(),
                    amount: calculated
                        .amount
                        .map(|amount| amount.normalize().to_string()),
                })
            })
            .collect();
        status.valuations = data
            .valuations
            .into_iter()
            .map(|value| ValuationInput {
                account_id: value.account_id.to_string(),
                currency: value.currency.code().into(),
                balance: value.balance.map(|amount| amount.normalize().to_string()),
                invested_amount: value
                    .invested_amount
                    .map(|amount| amount.normalize().to_string()),
            })
            .collect();
        status.exchange_rates = data
            .exchange_rates
            .into_iter()
            .map(|rate| RateInput {
                date: rate.rate_date.to_string(),
                from_currency: rate.from_currency.code().into(),
                to_currency: rate.to_currency.code().into(),
                rate: rate.rate.normalize().to_string(),
            })
            .collect();
    }
    tx.commit().await?;
    Ok(Json(status))
}

async fn save_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<SaveStatus>,
) -> Result<Json<Saved>, ApiError> {
    let (mut tx, portfolio_id) = authorize(&state.pool, &headers, true).await?;
    let (expected, changes) = parse_changes(request)?;
    let date = changes.date;

    let row: Option<(u64, u64)> = sqlx::query_as(
        "SELECT id, revision FROM snapshots WHERE portfolio_id = ? AND snapshot_date = ? FOR UPDATE",
    )
    .bind(portfolio_id)
    .bind(date)
    .fetch_optional(&mut *tx)
    .await
    .map_err(write_conflict)?;
    let saved = if let Some((id, revision)) = row {
        let original = snapshots::read_details(&mut tx, id, date).await?;
        let updated = merge_changes(original.clone(), changes);
        if updated == original {
            Saved {
                date: date.to_string(),
                revision: revision.to_string(),
                changed: false,
            }
        } else {
            if expected != Some(revision) {
                return Err(SnapshotError::StaleRevision.into());
            }
            let version = snapshots::replace_in(
                &mut tx,
                portfolio_id,
                SnapshotVersion { id, revision },
                &updated,
            )
            .await
            .map_err(snapshot_conflict)?;
            Saved {
                date: date.to_string(),
                revision: version.revision.to_string(),
                changed: true,
            }
        }
    } else {
        if expected.is_some() {
            return Err(SnapshotError::StaleRevision.into());
        }
        let version = snapshots::create_in(&mut tx, portfolio_id, &changes)
            .await
            .map_err(snapshot_conflict)?;
        Saved {
            date: date.to_string(),
            revision: version.revision.to_string(),
            changed: true,
        }
    };

    tx.commit().await.map_err(write_conflict)?;
    Ok(Json(saved))
}

async fn replace_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ReplaceSnapshot>,
) -> Result<Json<Saved>, ApiError> {
    let (mut tx, portfolio_id) = authorize(&state.pool, &headers, true).await?;
    let version = SnapshotVersion {
        id: positive_id(&request.snapshot_id)?,
        revision: positive_id(&request.expected_revision)?,
    };
    let data = parse_snapshot(
        &request.date,
        request.valuations,
        request.exchange_rates,
        true,
    )?;
    let version = snapshots::replace_in(&mut tx, portfolio_id, version, &data)
        .await
        .map_err(snapshot_conflict)?;
    tx.commit().await.map_err(write_conflict)?;
    Ok(Json(Saved {
        date: data.date.to_string(),
        revision: version.revision.to_string(),
        changed: true,
    }))
}

async fn delete_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<SnapshotGuard>,
) -> Result<Json<Completed>, ApiError> {
    let (mut tx, portfolio_id) = authorize(&state.pool, &headers, true).await?;
    let version = SnapshotVersion {
        id: positive_id(&request.snapshot_id)?,
        revision: positive_id(&request.expected_revision)?,
    };
    snapshots::delete_in(&mut tx, portfolio_id, version)
        .await
        .map_err(snapshot_conflict)?;
    tx.commit().await.map_err(write_conflict)?;
    Ok(Json(Completed { success: true }))
}

fn parse_changes(request: SaveStatus) -> Result<(Option<u64>, SnapshotData), ApiError> {
    if request.valuations.is_empty() && request.exchange_rates.is_empty() {
        return Err(invalid("Supply at least one valuation or exchange rate."));
    }
    if request.valuations.len() > 50 || request.exchange_rates.len() > 6 {
        return Err(invalid(
            "A request can contain up to 50 valuations and six exchange rates.",
        ));
    }
    let expected = request
        .expected_revision
        .as_deref()
        .map(positive_id)
        .transpose()?;
    let data = parse_snapshot(
        &request.date,
        request.valuations,
        request.exchange_rates,
        false,
    )?;
    Ok((expected, data))
}

fn parse_snapshot(
    date: &str,
    inputs: Vec<ValuationInput>,
    rate_inputs: Vec<RateInput>,
    allow_unknown: bool,
) -> Result<SnapshotData, ApiError> {
    let date = parse_date(date)?;
    let mut accounts = HashSet::new();
    let mut valuations = Vec::new();
    for input in inputs {
        let account_id = positive_id(&input.account_id)?;
        let currency = Currency::try_from(input.currency)?;
        if !accounts.insert((account_id, currency.code())) {
            return Err(invalid("Supply each account and currency only once."));
        }
        let balance = input.balance.as_deref().map(amount).transpose()?;
        let invested_amount = input.invested_amount.as_deref().map(amount).transpose()?;
        if !allow_unknown && balance.is_none() && invested_amount.is_none() {
            return Err(invalid(
                "Each valuation must supply a balance or an invested amount.",
            ));
        }
        valuations.push(Valuation {
            account_id,
            currency,
            balance,
            invested_amount,
        });
    }
    let mut pairs = HashSet::new();
    let mut exchange_rates = Vec::new();
    for input in rate_inputs {
        let from_currency = Currency::try_from(input.from_currency)?;
        let to_currency = Currency::try_from(input.to_currency)?;
        if !pairs.insert((from_currency.code(), to_currency.code())) {
            return Err(invalid("Supply each exchange-rate pair only once."));
        }
        let rate = amount(&input.rate)?;
        if from_currency == to_currency || rate <= Decimal::ZERO {
            return Err(invalid(
                "Exchange rates must be positive and between distinct currencies.",
            ));
        }
        exchange_rates.push(ExchangeRate {
            from_currency,
            to_currency,
            rate_date: parse_date(&input.date)?,
            rate,
        });
    }
    Ok(SnapshotData {
        date,
        valuations,
        exchange_rates,
    })
}

fn merge_changes(mut original: SnapshotData, changes: SnapshotData) -> SnapshotData {
    for value in changes.valuations {
        if let Some(existing) = original.valuations.iter_mut().find(|existing| {
            (existing.account_id, existing.currency) == (value.account_id, value.currency)
        }) {
            existing.balance = value.balance.or(existing.balance);
            existing.invested_amount = value.invested_amount.or(existing.invested_amount);
        } else {
            original.valuations.push(value);
        }
    }
    for rate in changes.exchange_rates {
        if let Some(existing) = original.exchange_rates.iter_mut().find(|existing| {
            (existing.from_currency, existing.to_currency) == (rate.from_currency, rate.to_currency)
        }) {
            *existing = rate;
        } else {
            original.exchange_rates.push(rate);
        }
    }
    original
}

fn snapshot_conflict(error: SnapshotError) -> ApiError {
    match error {
        SnapshotError::Database(error) => write_conflict(error),
        _ => error.into(),
    }
}

fn write_conflict(error: sqlx::Error) -> ApiError {
    let concurrent = error
        .as_database_error()
        .and_then(|error| error.code())
        .is_some_and(|code| code == "40001");
    if concurrent {
        return SnapshotError::StaleRevision.into();
    }
    error.into()
}
