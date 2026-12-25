use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use sqlx::{MySql, MySqlConnection, Transaction};

use super::{amount, invalid, owner, parse_date, positive_id, ApiError, AppState};
use crate::cash_flows::{
    CashFlowInput, CashFlowPeriod, CashFlowRange, CashFlowRecord, RecordCashFlows,
    RecordedCashFlows, SnapshotTiming, UpdateCashFlowTiming, UpdatedCashFlowTiming,
};

#[derive(PartialEq, sqlx::FromRow)]
struct FlowTiming {
    occurred_on: NaiveDate,
    effective_on: NaiveDate,
    boundary_known: bool,
}

impl FlowTiming {
    fn new(occurred_on: NaiveDate, timing: SnapshotTiming) -> Result<Self, ApiError> {
        let effective_on = match timing {
            SnapshotTiming::NextDay => occurred_on
                .succ_opt()
                .filter(|date| date.to_string().len() == 10)
                .ok_or_else(|| invalid("The effective cash flow date is out of range."))?,
            _ => occurred_on,
        };
        Ok(Self {
            occurred_on,
            effective_on,
            boundary_known: timing != SnapshotTiming::Unknown,
        })
    }

    fn snapshot_timing(&self) -> SnapshotTiming {
        if !self.boundary_known {
            SnapshotTiming::Unknown
        } else if self.effective_on > self.occurred_on {
            SnapshotTiming::NextDay
        } else {
            SnapshotTiming::SameDay
        }
    }
}

#[derive(PartialEq, sqlx::FromRow)]
struct Entry {
    account_id: u64,
    #[sqlx(flatten)]
    timing: FlowTiming,
    currency: String,
    amount: Decimal,
}

#[derive(sqlx::FromRow)]
struct ListedFlow {
    source_id: String,
    #[sqlx(flatten)]
    timing: FlowTiming,
    platform: String,
    currency: String,
    amount: Decimal,
}

pub(super) async fn browser_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(range): Query<CashFlowRange>,
) -> Result<Json<CashFlowPeriod>, ApiError> {
    let owner = owner(&state, &headers).await?;
    let mut tx = state.pool.begin().await?;
    let period = list(&mut tx, owner.portfolio_id, range).await?;
    tx.commit().await?;
    Ok(Json(period))
}

pub(super) async fn list(
    connection: &mut MySqlConnection,
    portfolio_id: u64,
    range: CashFlowRange,
) -> Result<CashFlowPeriod, ApiError> {
    let from = parse_date(&range.from)?;
    let through = parse_date(&range.through)?;
    if from >= through {
        return Err(invalid("The opening date must precede the closing date."));
    }

    let rows: Vec<ListedFlow> = sqlx::query_as(
        "SELECT f.source_id, f.occurred_on, f.effective_on, f.boundary_known,
                a.name AS platform, f.currency, f.amount
         FROM cash_flows f
         JOIN tracked_accounts a ON a.portfolio_id = f.portfolio_id AND a.id = f.account_id
         WHERE f.portfolio_id = ?
           AND ((f.effective_on > ? AND f.effective_on <= ?)
                OR (NOT f.boundary_known AND f.occurred_on = ?))
         ORDER BY f.occurred_on DESC, f.source_id",
    )
    .bind(portfolio_id)
    .bind(from)
    .bind(through)
    .bind(from)
    .fetch_all(&mut *connection)
    .await?;
    let tracked_platforms = sqlx::query_scalar(
        "SELECT a.name FROM tracked_accounts a
         WHERE a.portfolio_id = ? AND EXISTS (
             SELECT 1 FROM cash_flows f
             WHERE f.portfolio_id = a.portfolio_id AND f.account_id = a.id AND f.effective_on <= ?
         )",
    )
    .bind(portfolio_id)
    .bind(through)
    .fetch_all(connection)
    .await?;
    let cash_flows = rows
        .into_iter()
        .map(|flow| {
            let date = flow.timing.occurred_on;
            let snapshot_timing = flow.timing.snapshot_timing();
            CashFlowRecord {
                source_id: flow.source_id,
                date: date.to_string(),
                snapshot_timing: Some(snapshot_timing),
                uncertain_boundary: snapshot_timing == SnapshotTiming::Unknown
                    && (date == from || date == through),
                platform: flow.platform,
                currency: flow.currency,
                amount: flow.amount.normalize().to_string(),
            }
        })
        .collect();
    Ok(CashFlowPeriod {
        cash_flows,
        tracked_platforms,
    })
}

pub(super) async fn record(
    mut tx: Transaction<'_, MySql>,
    portfolio_id: u64,
    batch: RecordCashFlows,
) -> Result<RecordedCashFlows, ApiError> {
    let count = batch.cash_flows.len();
    if !(1..=500).contains(&count) {
        return Err(invalid("Supply between 1 and 500 cash flows."));
    }
    let mut entries = batch
        .cash_flows
        .into_iter()
        .map(parse_entry)
        .collect::<Result<Vec<_>, _>>()?;
    entries.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
    if entries.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return Err(invalid("Supply each cash flow source ID once per batch."));
    }

    let mut inserted = 0;
    for (source_id, entry) in entries {
        let result = sqlx::query(
            "INSERT INTO cash_flows
                (portfolio_id, account_id, source_id, occurred_on, effective_on, boundary_known, currency, amount)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(portfolio_id)
        .bind(entry.account_id)
        .bind(&source_id)
        .bind(entry.timing.occurred_on)
        .bind(entry.timing.effective_on)
        .bind(entry.timing.boundary_known)
        .bind(&entry.currency)
        .bind(entry.amount)
        .execute(&mut *tx)
        .await;
        match result {
            Ok(_) => inserted += 1,
            Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
                let saved: Entry = sqlx::query_as(
                    "SELECT account_id, occurred_on, effective_on, boundary_known, currency, amount FROM cash_flows
                     WHERE portfolio_id = ? AND source_id = ? FOR SHARE",
                )
                .bind(portfolio_id)
                .bind(source_id)
                .fetch_one(&mut *tx)
                .await?;
                if saved != entry {
                    return Err(ApiError::new(
                        StatusCode::CONFLICT,
                        "A cash flow source ID already exists with different details.",
                    ));
                }
            }
            Err(sqlx::Error::Database(error)) if error.is_foreign_key_violation() => {
                return Err(invalid(
                    "A cash flow account is unavailable in this portfolio.",
                ));
            }
            Err(error) => return Err(error.into()),
        }
    }

    tx.commit().await?;
    Ok(RecordedCashFlows {
        inserted,
        already_recorded: count - inserted,
    })
}

pub(super) async fn update_timing(
    mut tx: Transaction<'_, MySql>,
    portfolio_id: u64,
    request: UpdateCashFlowTiming,
) -> Result<UpdatedCashFlowTiming, ApiError> {
    validate_source_id(&request.source_id)?;
    let saved: FlowTiming = sqlx::query_as(
        "SELECT occurred_on, effective_on, boundary_known FROM cash_flows
         WHERE portfolio_id = ? AND source_id = ? FOR UPDATE",
    )
    .bind(portfolio_id)
    .bind(&request.source_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| {
        ApiError::new(
            StatusCode::NOT_FOUND,
            "Cash flow not found in this portfolio.",
        )
    })?;

    let current = saved.snapshot_timing();
    let changed = current != request.snapshot_timing;
    if changed {
        if current != request.expected_snapshot_timing {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "The cash flow timing changed. List cash flows before retrying.",
            ));
        }
        let timing = FlowTiming::new(saved.occurred_on, request.snapshot_timing)?;
        sqlx::query(
            "UPDATE cash_flows SET effective_on = ?, boundary_known = ?
             WHERE portfolio_id = ? AND source_id = ?",
        )
        .bind(timing.effective_on)
        .bind(timing.boundary_known)
        .bind(portfolio_id)
        .bind(&request.source_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(UpdatedCashFlowTiming { changed })
}

fn validate_source_id(source_id: &str) -> Result<(), ApiError> {
    if source_id.is_empty()
        || source_id.trim() != source_id
        || source_id.chars().count() > 191
        || source_id.chars().any(char::is_control)
    {
        return Err(invalid(
            "Supply a cash flow source ID of up to 191 characters.",
        ));
    }
    Ok(())
}

fn parse_entry(input: CashFlowInput) -> Result<(String, Entry), ApiError> {
    validate_source_id(&input.source_id)?;
    if !matches!(input.currency.as_str(), "CZK" | "EUR" | "USD") {
        return Err(invalid("Use CZK, EUR, or USD for each cash flow."));
    }
    let timing = FlowTiming::new(parse_date(&input.date)?, input.snapshot_timing)?;
    Ok((
        input.source_id,
        Entry {
            account_id: positive_id(&input.account_id)?,
            timing,
            currency: input.currency,
            amount: amount(&input.amount)?,
        },
    ))
}
