use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use sqlx::{MySql, MySqlPool, Transaction};

pub fn valid_username(username: &str) -> bool {
    !username.is_empty()
        && username.chars().count() <= 191
        && username.trim() == username
        && !username.chars().any(char::is_control)
}

pub fn hash_password(password: &str) -> Result<String, &'static str> {
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| "could not generate a password salt")?;
    let salt = SaltString::encode_b64(&random).map_err(|_| "could not encode the password salt")?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|_| "could not hash the password")
}

pub(crate) fn verify_password(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|hash| {
        Argon2::default()
            .verify_password(password.as_bytes(), &hash)
            .is_ok()
    })
}

pub async fn provision(
    pool: &MySqlPool,
    username: &str,
    portfolio: &str,
    hash: &str,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    let user_id = sqlx::query("INSERT INTO users (username, password_hash) VALUES (?, ?)")
        .bind(username)
        .bind(hash)
        .execute(&mut *tx)
        .await?
        .last_insert_id();
    let portfolio_id = sqlx::query("INSERT INTO portfolios (owner_user_id, name) VALUES (?, ?)")
        .bind(user_id)
        .bind(portfolio)
        .execute(&mut *tx)
        .await?
        .last_insert_id();
    sqlx::query("INSERT INTO portfolio_memberships (portfolio_id, user_id) VALUES (?, ?)")
        .bind(portfolio_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

pub async fn reset_password(
    pool: &MySqlPool,
    username: &str,
    hash: &str,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    let user_id: u64 = sqlx::query_scalar("SELECT id FROM users WHERE username = ? FOR UPDATE")
        .bind(username)
        .fetch_one(&mut *tx)
        .await?;
    sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
        .bind(hash)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = ?")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

pub(crate) async fn save_session(
    tx: &mut Transaction<'_, MySql>,
    user_id: u64,
    verified_hash: &str,
    token_hash: &[u8],
) -> Result<bool, sqlx::Error> {
    let current_hash: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = ? FOR SHARE")
            .bind(user_id)
            .fetch_one(&mut **tx)
            .await?;
    if current_hash != verified_hash {
        return Ok(false);
    }

    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, expires_at)
         VALUES (?, ?, TIMESTAMPADD(HOUR, 8, UTC_TIMESTAMP()))",
    )
    .bind(token_hash)
    .bind(user_id)
    .execute(&mut **tx)
    .await?;
    Ok(true)
}
