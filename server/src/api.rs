mod agent;
mod analytics;
mod cash_flows;
mod dividend_fx;
mod dividend_import;
mod dividend_summary;
mod dividends;
mod earnings;
mod invested;
mod portfolio;

use axum::{
    extract::{DefaultBodyLimit, Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::MySqlPool;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

use crate::{
    owners::{hash_password, save_session, valid_username, verify_password},
    snapshots::SnapshotError,
};

const COOKIE_NAME: &str = "__Host-worthly-session";
const SESSION_SECONDS: u32 = 8 * 60 * 60;

#[derive(Clone)]
pub struct AppState {
    pool: MySqlPool,
    origin: HeaderValue,
    dummy_hash: Arc<str>,
    login_window: Arc<Mutex<(Instant, u32)>>,
    password_workers: Arc<Semaphore>,
    dividend_reference_rates: dividend_fx::ReferenceCache,
    dividend_imports: dividend_import::Imports,
}

impl AppState {
    pub fn new(pool: MySqlPool, origin: HeaderValue) -> Result<Self, &'static str> {
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(|_| "could not initialize login")?;
        Ok(Self {
            pool,
            origin,
            dummy_hash: hash_password(&hex::encode(bytes))?.into(),
            login_window: Arc::new(Mutex::new((Instant::now(), 0))),
            password_workers: Arc::new(Semaphore::new(2)),
            dividend_reference_rates: dividend_fx::ReferenceCache::default(),
            dividend_imports: dividend_import::Imports::default(),
        })
    }

    pub fn with_trading212_key_file(
        mut self,
        path: &std::path::Path,
    ) -> Result<Self, &'static str> {
        self.dividend_imports.load_key(path)?;
        Ok(self)
    }

    fn allow_login(&self) -> Result<(), ApiError> {
        let mut window = self.login_window.lock().map_err(|_| ApiError::internal())?;
        if window.0.elapsed() >= Duration::from_secs(60) {
            *window = (Instant::now(), 0);
        }
        if window.1 >= 12 {
            return Err(ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "Too many sign-in attempts. Try again in a minute.",
            ));
        }
        window.1 += 1;
        Ok(())
    }
}

pub fn router(state: AppState) -> Router {
    let agent_routes = agent::router(state.clone());
    Router::new()
        .nest(
            "/api",
            Router::new()
                .route("/session", get(session).post(login).delete(logout))
                .route("/portfolio", get(portfolio::load))
                .route("/cash-flows", get(cash_flows::browser_list))
                .route("/earnings", get(earnings::list).post(earnings::create))
                .route("/earnings/settings", put(earnings::save_settings))
                .route("/earnings/{id}", put(earnings::replace))
                .route("/dividends", get(dividends::browser_list))
                .route("/dividends/summary", get(dividend_summary::browser_summary))
                .route(
                    "/dividends/import/trading212/preview",
                    get(dividend_import::preview_status)
                        .post(dividend_import::preview)
                        .layer(DefaultBodyLimit::max(8 * 1024)),
                )
                .route(
                    "/dividends/import/trading212/apply",
                    post(dividend_import::apply).layer(DefaultBodyLimit::max(1024 * 1024)),
                )
                .route(
                    "/dividends/import/trading212/connections",
                    get(dividend_import::list_connections)
                        .delete(dividend_import::forget_connection)
                        .layer(DefaultBodyLimit::max(1024)),
                )
                .route(
                    "/dividends/import/trading212/latest-recorded",
                    get(dividend_import::latest_recorded),
                )
                .route("/platforms", post(portfolio::change_platforms))
                .route("/snapshots", post(portfolio::create_snapshot))
                .route(
                    "/snapshots/{id}",
                    put(portfolio::replace_snapshot).delete(portfolio::delete_snapshot),
                )
                .fallback(|| async { ApiError::new(StatusCode::NOT_FOUND, "Endpoint not found.") })
                .layer(DefaultBodyLimit::max(128 * 1024))
                .layer(middleware::from_fn_with_state(
                    state.clone(),
                    browser_boundary,
                ))
                .with_state(state),
        )
        .nest("/agent", agent_routes)
}

async fn browser_boundary(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let response = if matches!(*request.method(), Method::GET | Method::HEAD)
        || (request.headers().get(header::ORIGIN) == Some(&state.origin)
            && request.headers().get("x-worthly-request") == Some(&HeaderValue::from_static("1")))
    {
        next.run(request).await
    } else {
        ApiError::new(StatusCode::FORBIDDEN, "Request origin was rejected.").into_response()
    };
    private_response(response)
}

fn private_response(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Credentials {
    username: String,
    password: String,
}

#[derive(Serialize)]
struct Session {
    username: String,
}

async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(credentials): Json<Credentials>,
) -> Result<impl IntoResponse, ApiError> {
    let worker = state
        .password_workers
        .clone()
        .try_acquire_owned()
        .map_err(|_| {
            ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "Sign-in is busy. Please try again.",
            )
        })?;
    state.allow_login()?;
    if !valid_username(&credentials.username) || credentials.password.len() > 1024 {
        return Err(ApiError::invalid_login());
    }
    let user: Option<(u64, String)> =
        sqlx::query_as("SELECT id, password_hash FROM users WHERE username = ?")
            .bind(&credentials.username)
            .fetch_optional(&state.pool)
            .await?;
    let hash = user
        .as_ref()
        .map_or_else(|| state.dummy_hash.to_string(), |(_, hash)| hash.clone());
    let verified = tokio::task::spawn_blocking(move || {
        let _worker = worker;
        verify_password(&credentials.password, &hash)
    })
    .await
    .map_err(|_| ApiError::internal())?;
    let (user_id, hash) = user
        .filter(|_| verified)
        .ok_or_else(ApiError::invalid_login)?;

    let mut token = [0; 32];
    getrandom::fill(&mut token).map_err(|_| ApiError::internal())?;
    let token_hash = Sha256::digest(token);
    let mut tx = state.pool.begin().await?;
    if !save_session(&mut tx, user_id, &hash[..], &token_hash[..]).await? {
        return Err(ApiError::invalid_login());
    }
    if let Some(old_token) = session_hash(&headers) {
        sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
            .bind(&old_token[..])
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    sqlx::query("DELETE FROM sessions WHERE expires_at <= UTC_TIMESTAMP() LIMIT 100")
        .execute(&state.pool)
        .await
        .ok();
    Ok((
        cookie(&hex::encode(token), SESSION_SECONDS),
        Json(Session {
            username: credentials.username,
        }),
    ))
}

async fn session(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Session>, ApiError> {
    let token_hash = session_hash(&headers).ok_or_else(ApiError::sign_in)?;
    let username = sqlx::query_scalar(
        "SELECT u.username FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ? AND s.expires_at > UTC_TIMESTAMP()",
    )
    .bind(&token_hash[..])
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(ApiError::sign_in)?;
    Ok(Json(Session { username }))
}

async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    if let Some(token_hash) = session_hash(&headers) {
        sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
            .bind(&token_hash[..])
            .execute(&state.pool)
            .await?;
    }
    Ok((StatusCode::NO_CONTENT, cookie("", 0)))
}

struct Owner {
    user_id: u64,
    portfolio_id: u64,
}

async fn owner(state: &AppState, headers: &HeaderMap) -> Result<Owner, ApiError> {
    let token_hash = session_hash(headers).ok_or_else(ApiError::sign_in)?;
    let (user_id, portfolio_id) = sqlx::query_as(
        "SELECT s.user_id, p.id
         FROM sessions s JOIN portfolios p ON p.owner_user_id = s.user_id
         JOIN portfolio_memberships m ON m.portfolio_id = p.id AND m.user_id = s.user_id
         WHERE s.token_hash = ? AND s.expires_at > UTC_TIMESTAMP()
         ORDER BY p.id LIMIT 1",
    )
    .bind(&token_hash[..])
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(ApiError::sign_in)?;
    Ok(Owner {
        user_id,
        portfolio_id,
    })
}

fn session_hash(headers: &HeaderMap) -> Option<[u8; 32]> {
    let value = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|line| line.split(';'))
        .find_map(|cookie| cookie.trim().strip_prefix("__Host-worthly-session="))?;
    let mut bytes = [0; 32];
    hex::decode_to_slice(value, &mut bytes).ok()?;
    Some(Sha256::digest(bytes).into())
}

fn cookie(token: &str, max_age: u32) -> [(header::HeaderName, String); 1] {
    [(
        header::SET_COOKIE,
        format!(
            "{COOKIE_NAME}={token}; Path=/; Max-Age={max_age}; HttpOnly; Secure; SameSite=Strict"
        ),
    )]
}

pub(super) struct ApiError {
    status: StatusCode,
    message: &'static str,
}

impl ApiError {
    fn new(status: StatusCode, message: &'static str) -> Self {
        Self { status, message }
    }

    fn internal() -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "The server could not complete the request.",
        )
    }

    fn sign_in() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "Sign in to your Worthly portfolio.",
        )
    }

    fn invalid_login() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "Invalid username or password.")
    }
}

fn parse_date(value: &str) -> Result<NaiveDate, ApiError> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .ok()
        .filter(|date| value.len() == 10 && (1000..=9999).contains(&date.year()))
        .ok_or_else(|| invalid("Supply a valid date in YYYY-MM-DD format."))
}

fn positive_id(value: &str) -> Result<u64, ApiError> {
    value
        .parse()
        .ok()
        .filter(|number| *number > 0)
        .ok_or_else(|| invalid("Account IDs and revisions must be positive integers."))
}

fn amount(value: &str) -> Result<Decimal, ApiError> {
    Decimal::from_str_exact(value)
        .map_err(|_| invalid("Use an exact decimal string for each amount and rate."))
}

fn invalid(message: &'static str) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, message)
}

#[derive(Serialize)]
struct ErrorMessage {
    message: &'static str,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(ErrorMessage {
                message: self.message,
            }),
        )
            .into_response()
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        let code = error
            .as_database_error()
            .and_then(|database| database.code());
        eprintln!(
            "Worthly API database operation failed (code {})",
            code.as_deref().unwrap_or("unavailable")
        );
        Self::internal()
    }
}

impl From<SnapshotError> for ApiError {
    fn from(error: SnapshotError) -> Self {
        match error {
            SnapshotError::NotFound => Self::new(StatusCode::NOT_FOUND, "Snapshot not found."),
            SnapshotError::DateConflict => Self::new(
                StatusCode::CONFLICT,
                "A snapshot already exists for that date.",
            ),
            SnapshotError::StaleRevision => Self::new(
                StatusCode::CONFLICT,
                "The snapshot changed. Reload the page before trying again.",
            ),
            SnapshotError::Invalid(message) => Self::new(StatusCode::UNPROCESSABLE_ENTITY, message),
            SnapshotError::Database(error) => error.into(),
        }
    }
}
