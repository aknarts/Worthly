use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::{MySql, MySqlPool, Transaction};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Currency {
    Czk,
    Eur,
    Usd,
}

impl Currency {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Czk => "CZK",
            Self::Eur => "EUR",
            Self::Usd => "USD",
        }
    }
}

impl TryFrom<String> for Currency {
    type Error = SnapshotError;

    fn try_from(code: String) -> Result<Self, Self::Error> {
        match code.as_str() {
            "CZK" => Ok(Self::Czk),
            "EUR" => Ok(Self::Eur),
            "USD" => Ok(Self::Usd),
            _ => Err(SnapshotError::Invalid("currency is not supported")),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, sqlx::FromRow)]
pub struct Valuation {
    pub account_id: u64,
    #[sqlx(try_from = "String")]
    pub currency: Currency,
    pub balance: Option<Decimal>,
    pub invested_amount: Option<Decimal>,
}

#[derive(Clone, Debug, Eq, PartialEq, sqlx::FromRow, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ExchangeRate {
    #[sqlx(try_from = "String")]
    pub from_currency: Currency,
    #[sqlx(try_from = "String")]
    pub to_currency: Currency,
    #[serde(rename = "date")]
    pub rate_date: NaiveDate,
    #[serde(with = "rust_decimal::serde::str")]
    pub rate: Decimal,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SnapshotData {
    pub date: NaiveDate,
    pub valuations: Vec<Valuation>,
    pub exchange_rates: Vec<ExchangeRate>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SnapshotVersion {
    pub id: u64,
    pub revision: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error("portfolio or snapshot not found")]
    NotFound,
    #[error("a snapshot already exists for that date")]
    DateConflict,
    #[error("the snapshot has changed since it was read")]
    StaleRevision,
    #[error("invalid snapshot: {0}")]
    Invalid(&'static str),
    #[error("snapshot database operation failed")]
    Database(#[from] sqlx::Error),
}

/// The caller must pass the user ID from a verified session or another trusted identity.
pub struct Snapshots {
    pool: MySqlPool,
}

impl Snapshots {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub async fn create(
        &self,
        user_id: u64,
        portfolio_id: u64,
        data: &SnapshotData,
    ) -> Result<SnapshotVersion, SnapshotError> {
        let mut tx = self.pool.begin().await?;
        require_owner(&mut tx, user_id, portfolio_id).await?;
        let version = create_in(&mut tx, portfolio_id, data).await?;
        tx.commit().await?;
        Ok(version)
    }

    /// Replaces the full snapshot if the expected revision is still current.
    pub async fn replace(
        &self,
        user_id: u64,
        portfolio_id: u64,
        version: SnapshotVersion,
        data: &SnapshotData,
    ) -> Result<SnapshotVersion, SnapshotError> {
        let mut tx = self.pool.begin().await?;
        require_owner(&mut tx, user_id, portfolio_id).await?;
        let version = replace_in(&mut tx, portfolio_id, version, data).await?;
        tx.commit().await?;
        Ok(version)
    }

    /// Reads the snapshot and its details at the same revision.
    pub async fn get(
        &self,
        user_id: u64,
        portfolio_id: u64,
        snapshot_id: u64,
    ) -> Result<(SnapshotVersion, SnapshotData), SnapshotError> {
        let mut tx = self.pool.begin().await?;
        require_owner(&mut tx, user_id, portfolio_id).await?;

        let (date, revision): (NaiveDate, u64) = sqlx::query_as(
            "SELECT snapshot_date, revision FROM snapshots WHERE portfolio_id = ? AND id = ? FOR SHARE",
        )
        .bind(portfolio_id)
        .bind(snapshot_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(SnapshotError::NotFound)?;
        let data = read_details(&mut tx, snapshot_id, date).await?;
        tx.commit().await?;
        Ok((
            SnapshotVersion {
                id: snapshot_id,
                revision,
            },
            data,
        ))
    }

    pub async fn delete(
        &self,
        user_id: u64,
        portfolio_id: u64,
        version: SnapshotVersion,
    ) -> Result<(), SnapshotError> {
        let mut tx = self.pool.begin().await?;
        require_owner(&mut tx, user_id, portfolio_id).await?;
        delete_in(&mut tx, portfolio_id, version).await?;
        tx.commit().await?;
        Ok(())
    }
}

/// The caller must authorize access to the portfolio within this transaction.
pub(crate) async fn delete_in(
    tx: &mut Transaction<'_, MySql>,
    portfolio_id: u64,
    version: SnapshotVersion,
) -> Result<(), SnapshotError> {
    let revision: u64 = sqlx::query_scalar(
        "SELECT revision FROM snapshots WHERE portfolio_id = ? AND id = ? FOR UPDATE",
    )
    .bind(portfolio_id)
    .bind(version.id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(SnapshotError::NotFound)?;
    if revision != version.revision {
        return Err(SnapshotError::StaleRevision);
    }
    sqlx::query("DELETE FROM snapshots WHERE portfolio_id = ? AND id = ?")
        .bind(portfolio_id)
        .bind(version.id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// The caller must authorize access to the portfolio within this transaction.
pub(crate) async fn create_in(
    tx: &mut Transaction<'_, MySql>,
    portfolio_id: u64,
    data: &SnapshotData,
) -> Result<SnapshotVersion, SnapshotError> {
    validate(data)?;
    let id = sqlx::query("INSERT INTO snapshots (portfolio_id, snapshot_date) VALUES (?, ?)")
        .bind(portfolio_id)
        .bind(data.date)
        .execute(&mut **tx)
        .await
        .map_err(snapshot_write_error)?
        .last_insert_id();
    insert_details(tx, portfolio_id, id, data).await?;
    Ok(SnapshotVersion { id, revision: 1 })
}

/// The caller must authorize access to the portfolio within this transaction.
pub(crate) async fn replace_in(
    tx: &mut Transaction<'_, MySql>,
    portfolio_id: u64,
    version: SnapshotVersion,
    data: &SnapshotData,
) -> Result<SnapshotVersion, SnapshotError> {
    validate(data)?;
    let updated = sqlx::query(
        "UPDATE snapshots SET snapshot_date = ?, revision = revision + 1
         WHERE portfolio_id = ? AND id = ? AND revision = ?",
    )
    .bind(data.date)
    .bind(portfolio_id)
    .bind(version.id)
    .bind(version.revision)
    .execute(&mut **tx)
    .await
    .map_err(snapshot_write_error)?;
    if updated.rows_affected() == 0 {
        return match sqlx::query_scalar::<_, u64>(
            "SELECT id FROM snapshots WHERE portfolio_id = ? AND id = ? FOR SHARE",
        )
        .bind(portfolio_id)
        .bind(version.id)
        .fetch_optional(&mut **tx)
        .await?
        {
            Some(_) => Err(SnapshotError::StaleRevision),
            None => Err(SnapshotError::NotFound),
        };
    }

    sqlx::query("DELETE FROM valuations WHERE snapshot_id = ?")
        .bind(version.id)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM exchange_rates WHERE snapshot_id = ?")
        .bind(version.id)
        .execute(&mut **tx)
        .await?;
    insert_details(tx, portfolio_id, version.id, data).await?;
    Ok(SnapshotVersion {
        revision: version.revision + 1,
        ..version
    })
}

pub(crate) async fn list(
    tx: &mut Transaction<'_, MySql>,
    portfolio_id: u64,
) -> Result<Vec<(SnapshotVersion, SnapshotData)>, SnapshotError> {
    let rows: Vec<(u64, u64, NaiveDate)> = sqlx::query_as(
        "SELECT id, revision, snapshot_date FROM snapshots WHERE portfolio_id = ?
         ORDER BY snapshot_date DESC",
    )
    .bind(portfolio_id)
    .fetch_all(&mut **tx)
    .await?;
    let mut snapshots = Vec::with_capacity(rows.len());
    for (id, revision, date) in rows {
        snapshots.push((
            SnapshotVersion { id, revision },
            read_details(tx, id, date).await?,
        ));
    }
    Ok(snapshots)
}

pub(crate) async fn read_details(
    tx: &mut Transaction<'_, MySql>,
    snapshot_id: u64,
    date: NaiveDate,
) -> Result<SnapshotData, SnapshotError> {
    let valuations = sqlx::query_as(
        "SELECT account_id, currency, balance, invested_amount FROM valuations
         WHERE snapshot_id = ? ORDER BY account_id, currency",
    )
    .bind(snapshot_id)
    .fetch_all(&mut **tx)
    .await?;
    let exchange_rates = sqlx::query_as(
        "SELECT from_currency, to_currency, rate_date, rate FROM exchange_rates
         WHERE snapshot_id = ? ORDER BY from_currency, to_currency",
    )
    .bind(snapshot_id)
    .fetch_all(&mut **tx)
    .await?;
    Ok(SnapshotData {
        date,
        valuations,
        exchange_rates,
    })
}

pub(crate) async fn require_owner(
    tx: &mut Transaction<'_, MySql>,
    user_id: u64,
    portfolio_id: u64,
) -> Result<(), SnapshotError> {
    sqlx::query_scalar::<_, u64>(
        "SELECT p.id FROM portfolios AS p
         JOIN portfolio_memberships AS m ON m.portfolio_id = p.id AND m.user_id = p.owner_user_id
         WHERE p.id = ? AND p.owner_user_id = ? FOR SHARE",
    )
    .bind(portfolio_id)
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(SnapshotError::NotFound)?;
    Ok(())
}

async fn insert_details(
    tx: &mut Transaction<'_, MySql>,
    portfolio_id: u64,
    snapshot_id: u64,
    data: &SnapshotData,
) -> Result<(), SnapshotError> {
    for valuation in &data.valuations {
        sqlx::query(
            "INSERT INTO valuations (portfolio_id, snapshot_id, account_id, currency, balance, invested_amount)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(portfolio_id)
        .bind(snapshot_id)
        .bind(valuation.account_id)
        .bind(valuation.currency.code())
        .bind(valuation.balance)
        .bind(valuation.invested_amount)
        .execute(&mut **tx)
        .await
        .map_err(valuation_write_error)?;
    }
    for rate in &data.exchange_rates {
        sqlx::query(
            "INSERT INTO exchange_rates (snapshot_id, from_currency, to_currency, rate_date, rate)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(snapshot_id)
        .bind(rate.from_currency.code())
        .bind(rate.to_currency.code())
        .bind(rate.rate_date)
        .bind(rate.rate)
        .execute(&mut **tx)
        .await
        .map_err(rate_write_error)?;
    }
    Ok(())
}

pub(crate) fn validate(data: &SnapshotData) -> Result<(), SnapshotError> {
    if data.valuations.is_empty() {
        return Err(SnapshotError::Invalid("at least one valuation is required"));
    }
    let mysql_years = 1000..=9999;
    if !mysql_years.contains(&data.date.year()) {
        return Err(SnapshotError::Invalid(
            "snapshot date is outside the supported range",
        ));
    }
    for rate in &data.exchange_rates {
        if !mysql_years.contains(&rate.rate_date.year()) {
            return Err(SnapshotError::Invalid(
                "exchange rate date is outside the supported range",
            ));
        }
        if rate.from_currency == rate.to_currency || rate.rate <= Decimal::ZERO {
            return Err(SnapshotError::Invalid(
                "exchange rate must be positive and between distinct currencies",
            ));
        }
    }
    Ok(())
}

fn snapshot_write_error(error: sqlx::Error) -> SnapshotError {
    match error.as_database_error() {
        Some(db) if db.is_unique_violation() => SnapshotError::DateConflict,
        _ => SnapshotError::Database(error),
    }
}

fn valuation_write_error(error: sqlx::Error) -> SnapshotError {
    match error.as_database_error() {
        Some(db) if db.is_unique_violation() => {
            SnapshotError::Invalid("duplicate account and currency")
        }
        Some(db) if db.is_foreign_key_violation() => {
            SnapshotError::Invalid("tracked account is not in this portfolio")
        }
        _ => SnapshotError::Database(error),
    }
}

fn rate_write_error(error: sqlx::Error) -> SnapshotError {
    match error.as_database_error() {
        Some(db) if db.is_unique_violation() => {
            SnapshotError::Invalid("duplicate exchange-rate pair")
        }
        _ => SnapshotError::Database(error),
    }
}
