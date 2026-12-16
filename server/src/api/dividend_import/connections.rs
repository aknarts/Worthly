use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use serde::{Deserialize, Serialize};
use sqlx::MySqlPool;
use std::path::Path;

use super::super::ApiError;

#[derive(Serialize, Deserialize)]
pub(super) struct Credentials {
    pub key: String,
    pub secret: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
pub(super) struct Connection {
    pub platform: String,
    pub demo: bool,
}

pub(super) struct ConnectionKey(LessSafeKey);

impl ConnectionKey {
    pub fn load(path: &Path) -> Result<Self, &'static str> {
        const ERROR: &str = "WORTHLY_TRADING212_KEY_FILE must point to a private 64-character hexadecimal key file.";
        let value = crate::agent::read_token(path).map_err(|_| ERROR)?;
        let mut bytes = [0; 32];
        hex::decode_to_slice(value, &mut bytes).map_err(|_| ERROR)?;
        UnboundKey::new(&AES_256_GCM, &bytes)
            .map(|key| Self(LessSafeKey::new(key)))
            .map_err(|_| ERROR)
    }

    pub async fn save(
        &self,
        pool: &MySqlPool,
        portfolio: u64,
        account: u64,
        demo: bool,
        credentials: &Credentials,
    ) -> Result<(), ApiError> {
        let mut bytes = serde_json::to_vec(credentials).map_err(|_| ApiError::internal())?;
        let mut nonce = [0; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|_| ApiError::internal())?;
        self.0
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(scope(portfolio, account, demo)),
                &mut bytes,
            )
            .map_err(|_| ApiError::internal())?;
        let encrypted = [nonce.as_slice(), &bytes].concat();
        sqlx::query(
            "INSERT INTO trading212_connections (portfolio_id, account_id, demo, credentials)
                     VALUES (?, ?, ?, ?) ON DUPLICATE KEY UPDATE credentials = ?",
        )
        .bind(portfolio)
        .bind(account)
        .bind(demo)
        .bind(&encrypted)
        .bind(&encrypted)
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn read(
        &self,
        pool: &MySqlPool,
        portfolio: u64,
        account: u64,
        demo: bool,
    ) -> Result<Option<Credentials>, ApiError> {
        let bytes: Option<Vec<u8>> = sqlx::query_scalar(
            "SELECT credentials FROM trading212_connections
                 WHERE portfolio_id = ? AND account_id = ? AND demo = ?",
        )
        .bind(portfolio)
        .bind(account)
        .bind(demo)
        .fetch_optional(pool)
        .await?;
        bytes
            .map(|mut bytes| {
                let (nonce, encrypted) = bytes
                    .split_first_chunk_mut::<NONCE_LEN>()
                    .ok_or_else(ApiError::internal)?;
                let plaintext = self
                    .0
                    .open_in_place(
                        Nonce::assume_unique_for_key(*nonce),
                        Aad::from(scope(portfolio, account, demo)),
                        encrypted,
                    )
                    .map_err(|_| ApiError::internal())?;
                serde_json::from_slice(plaintext).map_err(|_| ApiError::internal())
            })
            .transpose()
    }
}

fn scope(portfolio: u64, account: u64, demo: bool) -> [u8; 17] {
    let mut scope = [0; 17];
    scope[..8].copy_from_slice(&portfolio.to_be_bytes());
    scope[8..16].copy_from_slice(&account.to_be_bytes());
    scope[16] = u8::from(demo);
    scope
}

pub(super) async fn list(pool: &MySqlPool, portfolio: u64) -> Result<Vec<Connection>, ApiError> {
    Ok(sqlx::query_as(
        "SELECT a.name AS platform, c.demo FROM trading212_connections c
        JOIN tracked_accounts a ON a.portfolio_id = c.portfolio_id AND a.id = c.account_id
        WHERE c.portfolio_id = ? ORDER BY a.name, c.demo",
    )
    .bind(portfolio)
    .fetch_all(pool)
    .await?)
}

pub(super) async fn forget(
    pool: &MySqlPool,
    portfolio: u64,
    account: u64,
    demo: bool,
) -> Result<(), ApiError> {
    sqlx::query(
        "DELETE FROM trading212_connections WHERE portfolio_id = ? AND account_id = ? AND demo = ?",
    )
    .bind(portfolio)
    .bind(account)
    .bind(demo)
    .execute(pool)
    .await?;
    Ok(())
}
