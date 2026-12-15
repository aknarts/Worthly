use sqlx::migrate::Migrator;
use sqlx::mysql::{MySqlConnectOptions, MySqlSslMode};
use sqlx::ConnectOptions;
use std::path::Path;

pub mod agent;
pub mod analytics;
pub mod api;
pub mod cash_flows;
pub mod dividends;
#[path = "../../shared/ecb_rates.rs"]
mod ecb_rates;
pub mod owners;
#[path = "../../shared/portfolio/mod.rs"]
pub mod portfolio;
pub mod snapshots;

pub static MIGRATOR: Migrator = sqlx::migrate!();

#[derive(Debug, thiserror::Error)]
pub enum DatabaseConfigError {
    #[error("could not read the file containing the database URL")]
    Read(#[from] std::io::Error),
    #[error("the database URL is invalid")]
    Invalid,
}

pub fn database_options(path: &Path) -> Result<MySqlConnectOptions, DatabaseConfigError> {
    let url = std::fs::read_to_string(path)?;
    let options = url
        .trim()
        .parse::<MySqlConnectOptions>()
        .map_err(|_| DatabaseConfigError::Invalid)?;
    Ok(options
        .ssl_mode(MySqlSslMode::VerifyIdentity)
        .disable_statement_logging())
}
