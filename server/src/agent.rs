use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::MySqlPool;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

use crate::portfolio::earnings::{EarningsEntry, EarningsRecord};

pub const TOKEN_FILE_ENV: &str = "WORTHLY_MCP_TOKEN_FILE";

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct EarningsRecords {
    pub records: Vec<EarningsRecord>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplaceEarnings {
    /// Stable payroll record ID from list_earnings.
    pub id: String,
    /// Current record revision from list_earnings.
    pub revision: String,
    /// Complete replacement. Omitted amounts are saved as unknown.
    pub entry: EarningsEntry,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SnapshotDate {
    /// Portfolio date as YYYY-MM-DD. Use today's date for current status.
    pub date: String,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DateRange {
    /// Optional inclusive start date in YYYY-MM-DD.
    pub from: Option<String>,
    /// Optional inclusive end date in YYYY-MM-DD.
    pub through: Option<String>,
    /// Optional exclusive pagination cursor, returned as next_before.
    pub before: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ValuationInput {
    /// Exact account ID from list_platforms.
    pub account_id: String,
    /// Native currency of this valuation (CZK, USD, or EUR).
    pub currency: String,
    /// Exact current balance as a decimal string.
    pub balance: Option<String>,
    /// Exact invested amount as a decimal string.
    pub invested_amount: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RateInput {
    /// Effective date of this rate in YYYY-MM-DD.
    pub date: String,
    /// Currency to convert from (CZK, USD, or EUR).
    pub from_currency: String,
    /// Currency to convert to (CZK, USD, or EUR).
    pub to_currency: String,
    /// Positive exchange rate as an exact decimal string.
    pub rate: String,
}

#[derive(Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveStatus {
    /// Portfolio date as YYYY-MM-DD. Use today's date for current status.
    pub date: String,
    /// The revision returned by get_status for this date. Omit when creating a new snapshot.
    pub expected_revision: Option<String>,
    /// Up to 50 valuations to fill or change. Omitted values, accounts, and currencies stay as recorded.
    #[serde(default)]
    pub valuations: Vec<ValuationInput>,
    /// Supplied currency pairs are saved as given. Omitted rates stay as recorded.
    #[serde(default)]
    pub exchange_rates: Vec<RateInput>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SnapshotGuard {
    /// Stable snapshot ID from get_status.
    pub snapshot_id: String,
    /// The latest revision returned by get_status for that snapshot ID.
    pub expected_revision: String,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplaceSnapshot {
    /// Stable snapshot ID from get_status.
    pub snapshot_id: String,
    /// The latest revision returned by get_status for that snapshot ID.
    pub expected_revision: String,
    /// The date the replacement should have, in YYYY-MM-DD.
    pub date: String,
    /// Complete replacement valuations. Omitted accounts and currencies are removed.
    /// Omitted balances and invested amounts are saved as unknown.
    pub valuations: Vec<ValuationInput>,
    /// Complete replacement rates. Supply an empty list to clear all saved rates.
    pub exchange_rates: Vec<RateInput>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlatformSettings {
    pub name: String,
    /// Stock, Crypto, Realestate, Pension, Funds, or Saving.
    pub asset_type: String,
    pub active: bool,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlatformChange {
    Add {
        platform: PlatformSettings,
    },
    /// Name identifies the existing platform. Supply the desired name and settings in platform.
    Update {
        name: String,
        platform: PlatformSettings,
    },
    /// Deletes an unused platform by its current name.
    Delete {
        name: String,
    },
    /// Applies the supplied platform list and marks all other platforms inactive.
    /// Omit defaults to use the app's built-in list.
    Reset {
        defaults: Option<Vec<PlatformSettings>>,
    },
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangePlatforms {
    pub change: PlatformChange,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct Completed {
    pub success: bool,
}

#[derive(Deserialize, Serialize, JsonSchema, sqlx::FromRow)]
pub struct Platform {
    pub account_id: String,
    pub name: String,
    pub asset_type: String,
    pub active: bool,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct Platforms {
    pub platforms: Vec<Platform>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct Dates {
    pub dates: Vec<String>,
    pub next_before: Option<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct Status {
    pub date: String,
    pub id: Option<String>,
    pub revision: Option<String>,
    pub valuations: Vec<ValuationInput>,
    /// Ledger-derived invested amounts for display. Saved amounts are in valuations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invested_from_cash_flows: Vec<CashFlowInvestedAmount>,
    pub exchange_rates: Vec<RateInput>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct CashFlowInvestedAmount {
    pub account_id: String,
    pub currency: String,
    /// Exact amount, or null if a cash flow has unresolved snapshot timing.
    pub amount: Option<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct Saved {
    pub date: String,
    pub revision: String,
    pub changed: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum CredentialError {
    #[error("the username does not own that portfolio")]
    Portfolio,
    #[error("could not generate a credential")]
    Random,
    #[error("could not read or write the token file")]
    File(#[from] std::io::Error),
    #[error(
        "the token must be a private regular file containing a 64-character hexadecimal credential"
    )]
    Token,
    #[error("the credential database operation failed")]
    Database(#[from] sqlx::Error),
}

pub fn token_digest(token: &str) -> Option<[u8; 32]> {
    let mut bytes = [0; 32];
    hex::decode_to_slice(token, &mut bytes).ok()?;
    Some(Sha256::digest(bytes).into())
}

pub fn read_token(path: &Path) -> Result<String, CredentialError> {
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > 66 {
        return Err(CredentialError::Token);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(CredentialError::Token);
        }
    }
    let mut contents = String::new();
    file.take(67).read_to_string(&mut contents)?;
    let token = contents.trim().to_owned();
    token_digest(&token).ok_or(CredentialError::Token)?;
    Ok(token)
}

pub async fn owned_portfolios(
    pool: &MySqlPool,
    username: &str,
) -> Result<Vec<(u64, String)>, CredentialError> {
    Ok(sqlx::query_as(
        "SELECT p.id, p.name FROM users u JOIN portfolios p ON p.owner_user_id = u.id
         JOIN portfolio_memberships m ON m.portfolio_id = p.id AND m.user_id = u.id
         WHERE u.username = ? ORDER BY p.id",
    )
    .bind(username)
    .fetch_all(pool)
    .await?)
}

pub async fn issue(
    pool: &MySqlPool,
    username: &str,
    portfolio_id: u64,
    label: &str,
    can_write: bool,
    token_file: &Path,
) -> Result<u64, CredentialError> {
    let mut random = [0; 32];
    getrandom::fill(&mut random).map_err(|_| CredentialError::Random)?;
    let digest = Sha256::digest(random);

    let mut tx = pool.begin().await?;
    let credential = sqlx::query(
        "INSERT INTO agent_credentials (portfolio_id, user_id, label, token_hash, can_write, expires_at)
         SELECT p.id, u.id, ?, ?, ?, TIMESTAMPADD(DAY, 90, UTC_TIMESTAMP())
         FROM users u JOIN portfolios p ON p.owner_user_id = u.id
         JOIN portfolio_memberships m ON m.portfolio_id = p.id AND m.user_id = u.id
         WHERE u.username = ? AND p.id = ?",
    )
    .bind(label)
    .bind(&digest[..])
    .bind(can_write)
    .bind(username)
    .bind(portfolio_id)
    .execute(&mut *tx)
    .await?;
    if credential.rows_affected() != 1 {
        return Err(CredentialError::Portfolio);
    }

    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(token_file)?;
    if let Err(error) = writeln!(file, "{}", hex::encode(random)).and_then(|_| file.sync_all()) {
        let _ = std::fs::remove_file(token_file);
        return Err(error.into());
    }
    if let Err(error) = tx.commit().await {
        let _ = std::fs::remove_file(token_file);
        return Err(error.into());
    }
    Ok(credential.last_insert_id())
}

#[derive(sqlx::FromRow)]
pub struct CredentialInfo {
    pub id: u64,
    pub label: String,
    pub can_write: bool,
    pub expires_at: chrono::NaiveDateTime,
    pub revoked_at: Option<chrono::NaiveDateTime>,
}

pub async fn list_credentials(
    pool: &MySqlPool,
    username: &str,
    portfolio_id: u64,
) -> Result<Vec<CredentialInfo>, CredentialError> {
    Ok(sqlx::query_as(
        "SELECT a.id, a.label, a.can_write, a.expires_at, a.revoked_at FROM agent_credentials a
         JOIN portfolios p ON p.id = a.portfolio_id AND p.owner_user_id = a.user_id
         JOIN users u ON u.id = a.user_id
         WHERE u.username = ? AND a.portfolio_id = ? ORDER BY a.id",
    )
    .bind(username)
    .bind(portfolio_id)
    .fetch_all(pool)
    .await?)
}

pub async fn revoke(
    pool: &MySqlPool,
    username: &str,
    credential_id: u64,
) -> Result<bool, CredentialError> {
    let updated = sqlx::query(
        "UPDATE agent_credentials a
         JOIN portfolios p ON p.id = a.portfolio_id AND p.owner_user_id = a.user_id
         JOIN users u ON u.id = a.user_id
         SET a.revoked_at = UTC_TIMESTAMP()
         WHERE u.username = ? AND a.id = ? AND a.revoked_at IS NULL",
    )
    .bind(username)
    .bind(credential_id)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}
