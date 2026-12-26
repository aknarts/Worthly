use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{MySql, MySqlConnection, Transaction};
use std::collections::HashMap;

use super::{invested, owner, ApiError, AppState, Owner};
use crate::{
    agent::{PlatformChange, PlatformSettings},
    portfolio::{InvestedFromCashFlows, PlatformConfig},
    snapshots::{
        self, Currency, ExchangeRate, SnapshotData, SnapshotVersion, Snapshots, Valuation,
    },
};

#[derive(sqlx::FromRow)]
struct Account {
    id: u64,
    name: String,
    asset_type: String,
    active: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    platform: String,
    currency: Currency,
    #[serde(with = "rust_decimal::serde::str_option")]
    invested_amount: Option<Decimal>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    invested_from_cash_flows: Option<InvestedFromCashFlows>,
    #[serde(with = "rust_decimal::serde::str_option")]
    current_value_amount: Option<Decimal>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Snapshot {
    date: NaiveDate,
    entries: Vec<Entry>,
    exchange_rates: Vec<ExchangeRate>,
}

#[derive(Serialize)]
struct VersionedSnapshot {
    id: String,
    revision: String,
    snapshot: Snapshot,
}

#[derive(Serialize)]
pub(super) struct Portfolio {
    platforms: Vec<PlatformSettings>,
    snapshots: Vec<VersionedSnapshot>,
}

pub(super) async fn load(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Portfolio>, ApiError> {
    let owner = owner(&state, &headers).await?;
    let mut tx = state.pool.begin().await?;
    let data = load_portfolio(&mut tx, &owner).await?;
    tx.commit().await?;
    Ok(Json(data))
}

async fn load_portfolio(
    tx: &mut Transaction<'_, MySql>,
    owner: &Owner,
) -> Result<Portfolio, ApiError> {
    snapshots::require_owner(tx, owner.user_id, owner.portfolio_id).await?;
    let accounts = accounts(tx, owner.portfolio_id).await?;
    let names = accounts
        .iter()
        .map(|account| (account.id, &account.name))
        .collect::<HashMap<_, _>>();
    let history = snapshots::list(tx, owner.portfolio_id).await?;
    let invested = invested::load(
        tx,
        owner.portfolio_id,
        history.first().map(|(_, data)| data.date),
    )
    .await?;
    let mut snapshots = Vec::with_capacity(history.len());
    for (version, data) in history {
        let entries = data
            .valuations
            .into_iter()
            .map(|valuation| {
                Ok(Entry {
                    platform: (*names
                        .get(&valuation.account_id)
                        .ok_or_else(ApiError::internal)?)
                    .clone(),
                    currency: valuation.currency,
                    invested_amount: valuation.invested_amount.map(|amount| amount.normalize()),
                    invested_from_cash_flows: invested
                        .get(&(data.date, valuation.account_id, valuation.currency))
                        .copied(),
                    current_value_amount: valuation.balance.map(|amount| amount.normalize()),
                })
            })
            .collect::<Result<_, ApiError>>()?;
        snapshots.push(VersionedSnapshot {
            id: version.id.to_string(),
            revision: version.revision.to_string(),
            snapshot: Snapshot {
                date: data.date,
                entries,
                exchange_rates: data
                    .exchange_rates
                    .into_iter()
                    .map(|rate| ExchangeRate {
                        rate: rate.rate.normalize(),
                        ..rate
                    })
                    .collect(),
            },
        });
    }
    let platforms = accounts
        .into_iter()
        .map(|account| PlatformSettings {
            name: account.name,
            asset_type: account.asset_type,
            active: account.active,
        })
        .collect();
    Ok(Portfolio {
        platforms,
        snapshots,
    })
}

async fn accounts(
    connection: &mut MySqlConnection,
    portfolio_id: u64,
) -> Result<Vec<Account>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, name, asset_type, active FROM tracked_accounts
         WHERE portfolio_id = ? ORDER BY name",
    )
    .bind(portfolio_id)
    .fetch_all(connection)
    .await
}

async fn snapshot_data(
    state: &AppState,
    owner: &Owner,
    snapshot: Snapshot,
) -> Result<SnapshotData, ApiError> {
    let mut connection = state.pool.acquire().await?;
    let accounts = accounts(&mut connection, owner.portfolio_id).await?;
    let ids = accounts
        .into_iter()
        .map(|account| (account.name, account.id))
        .collect::<HashMap<_, _>>();
    let valuations = snapshot
        .entries
        .into_iter()
        .map(|entry| {
            let account_id = *ids.get(&entry.platform).ok_or_else(|| {
                ApiError::new(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "A platform in this snapshot no longer exists. Reload the page.",
                )
            })?;
            Ok(Valuation {
                account_id,
                currency: entry.currency,
                invested_amount: entry.invested_amount,
                balance: entry.current_value_amount,
            })
        })
        .collect::<Result<_, ApiError>>()?;
    Ok(SnapshotData {
        date: snapshot.date,
        valuations,
        exchange_rates: snapshot.exchange_rates,
    })
}

pub(super) async fn create_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(snapshot): Json<Snapshot>,
) -> Result<StatusCode, ApiError> {
    let owner = owner(&state, &headers).await?;
    let data = snapshot_data(&state, &owner, snapshot).await?;
    Snapshots::new(state.pool)
        .create(owner.user_id, owner.portfolio_id, &data)
        .await?;
    Ok(StatusCode::CREATED)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Replacement {
    revision: String,
    snapshot: Snapshot,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Revision {
    revision: String,
}

fn version(id: u64, revision: &str) -> Result<SnapshotVersion, ApiError> {
    let revision = revision
        .parse::<u64>()
        .ok()
        .filter(|revision| *revision > 0)
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Invalid snapshot revision.",
            )
        })?;
    Ok(SnapshotVersion { id, revision })
}

pub(super) async fn replace_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<u64>,
    Json(replacement): Json<Replacement>,
) -> Result<StatusCode, ApiError> {
    let owner = owner(&state, &headers).await?;
    let version = version(id, &replacement.revision)?;
    let data = snapshot_data(&state, &owner, replacement.snapshot).await?;
    Snapshots::new(state.pool)
        .replace(owner.user_id, owner.portfolio_id, version, &data)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn delete_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<u64>,
    Json(revision): Json<Revision>,
) -> Result<StatusCode, ApiError> {
    let owner = owner(&state, &headers).await?;
    Snapshots::new(state.pool)
        .delete(
            owner.user_id,
            owner.portfolio_id,
            version(id, &revision.revision)?,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn change_platforms(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(change): Json<PlatformChange>,
) -> Result<StatusCode, ApiError> {
    let owner = owner(&state, &headers).await?;
    let mut tx = state.pool.begin().await?;
    snapshots::require_owner(&mut tx, owner.user_id, owner.portfolio_id).await?;
    apply_platform_change(&mut tx, owner.portfolio_id, change).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn apply_platform_change(
    tx: &mut Transaction<'_, MySql>,
    portfolio_id: u64,
    change: PlatformChange,
) -> Result<(), ApiError> {
    match change {
        PlatformChange::Add { platform } => {
            validate_platform(&platform)?;
            sqlx::query("INSERT INTO tracked_accounts (portfolio_id, name, asset_type, active) VALUES (?, ?, ?, ?)")
                .bind(portfolio_id).bind(platform.name).bind(platform.asset_type).bind(platform.active)
                .execute(&mut **tx).await.map_err(platform_error)?;
        }
        PlatformChange::Update { name, platform } => {
            validate_platform(&platform)?;
            let updated = sqlx::query(
                "UPDATE tracked_accounts SET name = ?, asset_type = ?, active = ?
                 WHERE portfolio_id = ? AND name = ?",
            )
            .bind(platform.name)
            .bind(platform.asset_type)
            .bind(platform.active)
            .bind(portfolio_id)
            .bind(name)
            .execute(&mut **tx)
            .await
            .map_err(platform_error)?;
            require_platform(updated.rows_affected())?;
        }
        PlatformChange::Delete { name } => {
            let deleted =
                sqlx::query("DELETE FROM tracked_accounts WHERE portfolio_id = ? AND name = ?")
                    .bind(portfolio_id)
                    .bind(name)
                    .execute(&mut **tx)
                    .await
                    .map_err(platform_error)?;
            require_platform(deleted.rows_affected())?;
        }
        PlatformChange::Reset { defaults } => {
            let defaults = defaults.unwrap_or_else(|| {
                PlatformConfig::defaults()
                    .into_iter()
                    .map(|platform| PlatformSettings {
                        name: platform.name,
                        asset_type: platform.asset_type.code().into(),
                        active: platform.active,
                    })
                    .collect()
            });
            for platform in &defaults {
                validate_platform(platform)?;
            }
            sqlx::query("UPDATE tracked_accounts SET active = FALSE WHERE portfolio_id = ?")
                .bind(portfolio_id)
                .execute(&mut **tx)
                .await?;
            for platform in defaults {
                sqlx::query(
                    "INSERT INTO tracked_accounts (portfolio_id, name, asset_type, active) VALUES (?, ?, ?, ?)
                     AS incoming ON DUPLICATE KEY UPDATE asset_type = incoming.asset_type, active = incoming.active",
                )
                .bind(portfolio_id).bind(platform.name).bind(platform.asset_type).bind(platform.active)
                .execute(&mut **tx).await.map_err(platform_error)?;
            }
        }
    }
    Ok(())
}

fn validate_platform(platform: &PlatformSettings) -> Result<(), ApiError> {
    if !crate::owners::valid_username(&platform.name)
        || !matches!(
            platform.asset_type.as_str(),
            "Stock" | "Crypto" | "Realestate" | "Pension" | "Funds" | "Saving"
        )
    {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid platform name or asset type.",
        ));
    }
    Ok(())
}

fn require_platform(rows: u64) -> Result<(), ApiError> {
    if rows == 0 {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "Platform not found."));
    }
    Ok(())
}

fn platform_error(error: sqlx::Error) -> ApiError {
    match error.as_database_error() {
        Some(db) if db.is_unique_violation() => ApiError::new(
            StatusCode::CONFLICT,
            "A platform with this name already exists.",
        ),
        Some(db) if db.is_foreign_key_violation() => ApiError::new(
            StatusCode::CONFLICT,
            "This platform has snapshot, dividend, or cash-flow history. Mark it inactive to keep its history.",
        ),
        _ => error.into(),
    }
}
