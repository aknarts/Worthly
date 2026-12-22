use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::NaiveDate;
use serde::Deserialize;
use sqlx::{types::Json as DbJson, MySqlConnection, MySqlExecutor};

use super::{invalid, owner, positive_id, ApiError, AppState};
use crate::portfolio::{
    earnings::{
        ContractorAssumptions, ContractorSettings, EarningsAmounts, EarningsData, EarningsEntry,
        EarningsRecord,
    },
    Currency,
};

#[derive(sqlx::FromRow)]
struct EntryRow {
    id: u64,
    revision: u64,
    period: NaiveDate,
    currency: String,
    paid_on: Option<NaiveDate>,
    amounts: DbJson<EarningsAmounts>,
    principal_estimated: bool,
}

impl TryFrom<EntryRow> for EarningsRecord {
    type Error = ApiError;

    fn try_from(row: EntryRow) -> Result<Self, Self::Error> {
        let currency = match row.currency.as_str() {
            "CZK" => Currency::CZK,
            "EUR" => Currency::EUR,
            "USD" => Currency::USD,
            _ => return Err(ApiError::internal()),
        };
        Ok(record(
            row.id,
            row.revision,
            EarningsEntry {
                period: row.period,
                currency,
                paid_on: row.paid_on,
                amounts: row.amounts.0,
                principal_estimated: row.principal_estimated,
            },
        ))
    }
}

pub(super) async fn list(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<EarningsData>, ApiError> {
    let portfolio_id = owner(&state, &headers).await?.portfolio_id;
    let mut tx = state.pool.begin().await?;
    let records = list_records(&mut tx, portfolio_id).await?;
    let settings = sqlx::query_as::<_, (u64, DbJson<ContractorAssumptions>)>(
        "SELECT revision, assumptions FROM earnings_settings WHERE portfolio_id = ?",
    )
    .bind(portfolio_id)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(EarningsData {
        records,
        contractor: settings.map(|(revision, assumptions)| ContractorSettings {
            revision: revision.to_string(),
            assumptions: assumptions.0,
        }),
    }))
}

pub(super) async fn list_records(
    connection: &mut MySqlConnection,
    portfolio_id: u64,
) -> Result<Vec<EarningsRecord>, ApiError> {
    sqlx::query_as::<_, EntryRow>(
        "SELECT id, revision, period, currency, paid_on, amounts, principal_estimated
         FROM earnings WHERE portfolio_id = ? ORDER BY period DESC, currency",
    )
    .bind(portfolio_id)
    .fetch_all(connection)
    .await?
    .into_iter()
    .map(TryInto::try_into)
    .collect()
}

pub(super) async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(entry): Json<EarningsEntry>,
) -> Result<(StatusCode, Json<EarningsRecord>), ApiError> {
    let portfolio_id = owner(&state, &headers).await?.portfolio_id;
    let saved = create_record(&state.pool, portfolio_id, entry).await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

pub(super) async fn create_record<'e>(
    executor: impl MySqlExecutor<'e>,
    portfolio_id: u64,
    entry: EarningsEntry,
) -> Result<EarningsRecord, ApiError> {
    entry.validate().map_err(invalid)?;
    let result = sqlx::query(
        "INSERT INTO earnings (portfolio_id, period, currency, paid_on, amounts, principal_estimated)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(portfolio_id)
    .bind(entry.period)
    .bind(entry.currency.code())
    .bind(entry.paid_on)
    .bind(DbJson(&entry.amounts))
    .bind(entry.principal_estimated)
    .execute(executor)
    .await
    .map_err(entry_error)?;
    Ok(record(result.last_insert_id(), 1, entry))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Replacement {
    revision: String,
    entry: EarningsEntry,
}

pub(super) async fn replace(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(request): Json<Replacement>,
) -> Result<Json<EarningsRecord>, ApiError> {
    let portfolio_id = owner(&state, &headers).await?.portfolio_id;
    let saved = replace_record(
        &state.pool,
        portfolio_id,
        &id,
        &request.revision,
        request.entry,
    )
    .await?;
    Ok(Json(saved))
}

pub(super) async fn replace_record<'e>(
    executor: impl MySqlExecutor<'e>,
    portfolio_id: u64,
    id: &str,
    revision: &str,
    entry: EarningsEntry,
) -> Result<EarningsRecord, ApiError> {
    let id = positive_id(id)?;
    let revision = positive_id(revision)?;
    let next = next_revision(revision)?;
    entry.validate().map_err(invalid)?;
    let result = sqlx::query(
        "UPDATE earnings SET period = ?, currency = ?, paid_on = ?, amounts = ?,
             principal_estimated = ?, revision = ?
         WHERE portfolio_id = ? AND id = ? AND revision = ?",
    )
    .bind(entry.period)
    .bind(entry.currency.code())
    .bind(entry.paid_on)
    .bind(DbJson(&entry.amounts))
    .bind(entry.principal_estimated)
    .bind(next)
    .bind(portfolio_id)
    .bind(id)
    .bind(revision)
    .execute(executor)
    .await
    .map_err(entry_error)?;
    if result.rows_affected() != 1 {
        return Err(stale());
    }
    Ok(record(id, next, entry))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SettingsUpdate {
    revision: Option<String>,
    assumptions: ContractorAssumptions,
}

pub(super) async fn save_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<SettingsUpdate>,
) -> Result<Json<ContractorSettings>, ApiError> {
    let portfolio_id = owner(&state, &headers).await?.portfolio_id;
    let assumptions = request.assumptions;
    assumptions.validate().map_err(invalid)?;
    let next = if let Some(revision) = request.revision {
        let revision = positive_id(&revision)?;
        let next = next_revision(revision)?;
        let result = sqlx::query(
            "UPDATE earnings_settings SET assumptions = ?, revision = ?
             WHERE portfolio_id = ? AND revision = ?",
        )
        .bind(DbJson(&assumptions))
        .bind(next)
        .bind(portfolio_id)
        .bind(revision)
        .execute(&state.pool)
        .await?;
        if result.rows_affected() != 1 {
            return Err(stale());
        }
        next
    } else {
        sqlx::query("INSERT INTO earnings_settings (portfolio_id, assumptions) VALUES (?, ?)")
            .bind(portfolio_id)
            .bind(DbJson(&assumptions))
            .execute(&state.pool)
            .await
            .map_err(|error| {
                if error
                    .as_database_error()
                    .is_some_and(|db| db.is_unique_violation())
                {
                    stale()
                } else {
                    error.into()
                }
            })?;
        1
    };
    Ok(Json(ContractorSettings {
        revision: next.to_string(),
        assumptions,
    }))
}

fn record(id: u64, revision: u64, entry: EarningsEntry) -> EarningsRecord {
    EarningsRecord {
        id: id.to_string(),
        revision: revision.to_string(),
        entry,
    }
}

fn next_revision(revision: u64) -> Result<u64, ApiError> {
    revision.checked_add(1).ok_or_else(stale)
}

fn stale() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "This earnings item changed or is unavailable. Reload before trying again.",
    )
}

fn entry_error(error: sqlx::Error) -> ApiError {
    if error
        .as_database_error()
        .is_some_and(|db| db.is_unique_violation())
    {
        ApiError::new(
            StatusCode::CONFLICT,
            "An earnings entry already exists for that month and currency.",
        )
    } else {
        error.into()
    }
}
