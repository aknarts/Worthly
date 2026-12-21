mod connections;
mod reconciliation;
#[cfg(test)]
mod tests;
mod trading212;

use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::{watch, Semaphore};

use super::{dividends, invalid, owner, parse_date, session_hash, ApiError, AppState};
use crate::dividends::DividendInput;

const PREVIEW_TTL: Duration = Duration::from_secs(10 * 60);
const FETCH_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const MAX_DRAFTS: usize = 16;
const SAMPLE_SIZE: usize = 10;

#[derive(Clone)]
pub(super) struct Imports {
    drafts: Arc<Mutex<HashMap<[u8; 32], Draft>>>,
    fetches: Arc<Mutex<HashMap<[u8; 32], Fetch>>>,
    reads: Arc<Semaphore>,
    connection_key: Option<Arc<connections::ConnectionKey>>,
}

impl Default for Imports {
    fn default() -> Self {
        Self {
            drafts: Arc::default(),
            fetches: Arc::default(),
            reads: Arc::new(Semaphore::new(4)),
            connection_key: None,
        }
    }
}

impl Imports {
    pub fn load_key(&mut self, path: &Path) -> Result<(), &'static str> {
        self.connection_key = Some(Arc::new(connections::ConnectionKey::load(path)?));
        Ok(())
    }

    fn connection_key(&self) -> Result<&connections::ConnectionKey, ApiError> {
        self.connection_key
            .as_deref()
            .ok_or_else(|| invalid("Saved Trading 212 connections are unavailable on this server."))
    }
}

struct Fetch {
    portfolio_id: u64,
    account_id: u64,
    demo: bool,
    platform: String,
    state: watch::Receiver<FetchState>,
}

enum FetchState {
    Fetching(trading212::Progress),
    Finished(Instant, Result<ImportPreview, &'static str>),
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum FetchStatus {
    Fetching {
        platform: String,
        pages: usize,
        retry_in_seconds: Option<u64>,
    },
    Ready {
        platform: String,
        preview: ImportPreview,
    },
    Failed {
        message: &'static str,
    },
}

impl Fetch {
    fn expired(&self) -> bool {
        match &*self.state.borrow() {
            FetchState::Fetching(_) => self.state.has_changed().is_err(),
            FetchState::Finished(finished, _) => finished.elapsed() >= PREVIEW_TTL,
        }
    }

    fn status(&self) -> FetchStatus {
        match &*self.state.borrow() {
            FetchState::Fetching(progress) => FetchStatus::Fetching {
                platform: self.platform.clone(),
                pages: progress.pages,
                retry_in_seconds: progress
                    .retry_at
                    .and_then(|retry| retry.checked_duration_since(Instant::now()))
                    .map(|delay| delay.as_secs() + 1),
            },
            FetchState::Finished(_, Ok(preview)) => FetchStatus::Ready {
                platform: self.platform.clone(),
                preview: preview.clone(),
            },
            FetchState::Finished(_, Err(message)) => FetchStatus::Failed { message },
        }
    }
}

#[derive(Clone)]
struct Draft {
    id: String,
    created: Instant,
    portfolio_id: u64,
    account_id: String,
    payments: Arc<Vec<DividendInput>>,
    approved_new: HashSet<String>,
    review_candidates: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PreviewRequest {
    platform: String,
    api_key: Option<String>,
    api_secret: Option<String>,
    #[serde(default)]
    save_connection: bool,
    from: Option<String>,
    through: Option<String>,
    demo: bool,
}

#[derive(Clone, Serialize)]
pub(super) struct ImportPreview {
    preview_id: Option<String>,
    new_payments: usize,
    already_recorded: usize,
    missing_gross: usize,
    conflicts: usize,
    matches: usize,
    sample: Vec<PreviewPayment>,
    possible_duplicates: Vec<DuplicatePreview>,
}

#[derive(Clone, Serialize)]
struct PreviewPayment {
    source_id: String,
    date: String,
    ticker: String,
    amount: String,
    currency: String,
}

impl From<&DividendInput> for PreviewPayment {
    fn from(payment: &DividendInput) -> Self {
        Self {
            source_id: payment.source_id.clone(),
            date: payment.date.clone(),
            ticker: payment.ticker.clone(),
            amount: payment.amount.clone(),
            currency: payment.currency.clone(),
        }
    }
}

#[derive(Clone, Serialize)]
struct DuplicatePreview {
    payment: PreviewPayment,
    candidates: Vec<PreviewPayment>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ApplyRequest {
    preview_id: String,
    #[serde(default)]
    decisions: BTreeMap<String, DuplicateDecision>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum DuplicateDecision {
    Match { recorded_source_id: String },
    KeepSeparate,
}

#[derive(Serialize)]
pub(super) struct ApplyResult {
    inserted: usize,
    already_recorded: usize,
    needs_review: usize,
    conflicts: usize,
}

#[derive(Serialize)]
pub(super) struct Connections {
    storage_enabled: bool,
    connections: Vec<connections::Connection>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ConnectionSelection {
    platform: String,
    demo: bool,
}

pub(super) async fn list_connections(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Connections>, ApiError> {
    let owner = owner(&state, &headers).await?;
    let storage_enabled = state.dividend_imports.connection_key.is_some();
    let connections = if storage_enabled {
        connections::list(&state.pool, owner.portfolio_id).await?
    } else {
        Vec::new()
    };
    Ok(Json(Connections {
        storage_enabled,
        connections,
    }))
}

pub(super) async fn forget_connection(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ConnectionSelection>,
) -> Result<StatusCode, ApiError> {
    let owner = owner(&state, &headers).await?;
    state.dividend_imports.connection_key()?;
    let account_id = account_id(&state, owner.portfolio_id, &request.platform).await?;
    connections::forget(&state.pool, owner.portfolio_id, account_id, request.demo).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn latest_recorded(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(selection): Query<ConnectionSelection>,
) -> Result<Json<Option<NaiveDate>>, ApiError> {
    let owner = owner(&state, &headers).await?;
    let account_id = account_id(&state, owner.portfolio_id, &selection.platform).await?;
    let prefix = trading212::Environment::from_demo(selection.demo).source_prefix();
    let pattern = format!("{prefix}%");
    let latest = sqlx::query_scalar(
        "SELECT MAX(paid_on) FROM (
            SELECT paid_on FROM dividends
            WHERE portfolio_id = ? AND account_id = ? AND source_id LIKE ?
            UNION ALL
            SELECT d.paid_on FROM dividend_source_links l
            JOIN dividends d ON d.portfolio_id = l.portfolio_id AND d.account_id = l.account_id
                AND d.source_id = l.recorded_source_id
            WHERE l.portfolio_id = ? AND l.account_id = ? AND l.source_id LIKE ?
        ) AS recorded",
    )
    .bind(owner.portfolio_id)
    .bind(account_id)
    .bind(&pattern)
    .bind(owner.portfolio_id)
    .bind(account_id)
    .bind(&pattern)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(latest))
}

async fn account_id(state: &AppState, portfolio_id: u64, platform: &str) -> Result<u64, ApiError> {
    sqlx::query_scalar("SELECT id FROM tracked_accounts WHERE portfolio_id = ? AND name = ?")
        .bind(portfolio_id)
        .bind(platform)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| invalid("Choose a platform from this Worthly portfolio."))
}

pub(super) async fn preview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<PreviewRequest>,
) -> Result<(StatusCode, Json<FetchStatus>), ApiError> {
    let owner = owner(&state, &headers).await?;
    let session = session_hash(&headers).ok_or_else(ApiError::sign_in)?;
    let from = request.from.as_deref().map(parse_date).transpose()?;
    let through = request.through.as_deref().map(parse_date).transpose()?;
    if from
        .zip(through)
        .is_some_and(|(from, through)| from > through)
    {
        return Err(invalid("The start date must be on or before the end date."));
    }
    let account_id = account_id(&state, owner.portfolio_id, &request.platform).await?;
    let secret = request.api_secret.filter(|secret| !secret.is_empty());
    let credentials = if let Some(key) = request.api_key {
        if key.is_empty()
            || key.contains(':')
            || !valid_credential(&key)
            || secret
                .as_deref()
                .is_some_and(|secret| !valid_credential(secret))
        {
            return Err(invalid(
                "The Trading 212 API key or secret has an invalid format.",
            ));
        }
        let credentials = connections::Credentials { key, secret };
        if request.save_connection {
            state
                .dividend_imports
                .connection_key()?
                .save(
                    &state.pool,
                    owner.portfolio_id,
                    account_id,
                    request.demo,
                    &credentials,
                )
                .await?;
        }
        credentials
    } else {
        if secret.is_some() || request.save_connection {
            return Err(invalid(
                "Supply a Trading 212 API key to save a connection.",
            ));
        }
        state
            .dividend_imports
            .connection_key()?
            .read(&state.pool, owner.portfolio_id, account_id, request.demo)
            .await?
            .ok_or_else(|| {
                invalid(
                    "Enter the Trading 212 API key or select a platform with a saved connection.",
                )
            })?
    };
    let environment = trading212::Environment::from_demo(request.demo);

    let mut fetches = state
        .dividend_imports
        .fetches
        .lock()
        .map_err(|_| ApiError::internal())?;
    fetches.retain(|_, fetch| !fetch.expired());
    if let Some(fetch) = fetches
        .get(&session)
        .filter(|fetch| fetch.portfolio_id == owner.portfolio_id)
    {
        if matches!(*fetch.state.borrow(), FetchState::Fetching(_)) {
            return Ok((StatusCode::ACCEPTED, Json(fetch.status())));
        }
    }
    if fetches.values().any(|fetch| {
        fetch.portfolio_id == owner.portfolio_id
            && fetch.account_id == account_id
            && fetch.demo == request.demo
            && matches!(*fetch.state.borrow(), FetchState::Fetching(_))
    }) {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "Another session is already fetching dividends for this connection.",
        ));
    }
    if fetches.len() >= MAX_DRAFTS && !fetches.contains_key(&session) {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "Dividend previews are busy. Try again shortly.",
        ));
    }
    let worker = state
        .dividend_imports
        .reads
        .clone()
        .try_acquire_owned()
        .map_err(|_| {
            ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "Dividend previews are busy. Try again shortly.",
            )
        })?;
    {
        let mut drafts = state
            .dividend_imports
            .drafts
            .lock()
            .map_err(|_| ApiError::internal())?;
        drafts.remove(&session);
    }
    let (progress, receiver) =
        watch::channel(FetchState::Fetching(trading212::Progress::default()));
    let fetch = Fetch {
        portfolio_id: owner.portfolio_id,
        account_id,
        demo: request.demo,
        platform: request.platform,
        state: receiver,
    };
    let status = fetch.status();
    fetches.insert(session, fetch);
    drop(fetches);
    tokio::spawn(async move {
        let _worker = worker;
        let account_id = account_id.to_string();
        let history = tokio::time::timeout(
            FETCH_TIMEOUT,
            trading212::history(
                environment,
                &credentials.key,
                credentials.secret.as_deref(),
                &account_id,
                from,
                through,
                |state| {
                    progress.send_replace(FetchState::Fetching(state));
                },
            ),
        )
        .await;
        drop(credentials);
        let result = match history {
            Ok(Ok(history)) => {
                prepare_preview(&state, session, owner.portfolio_id, account_id, history)
                    .await
                    .map_err(|error| error.message)
            }
            Ok(Err(message)) => Err(message),
            Err(_) => {
                Err("Trading 212 did not finish returning the dividend history within 30 minutes.")
            }
        };
        progress.send_replace(FetchState::Finished(Instant::now(), result));
    });
    Ok((StatusCode::ACCEPTED, Json(status)))
}

pub(super) async fn preview_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Option<FetchStatus>>, ApiError> {
    let owner = owner(&state, &headers).await?;
    let session = session_hash(&headers).ok_or_else(ApiError::sign_in)?;
    let mut fetches = state
        .dividend_imports
        .fetches
        .lock()
        .map_err(|_| ApiError::internal())?;
    fetches.retain(|_, fetch| !fetch.expired());
    Ok(Json(
        fetches
            .get(&session)
            .filter(|fetch| fetch.portfolio_id == owner.portfolio_id)
            .map(Fetch::status),
    ))
}

async fn prepare_preview(
    state: &AppState,
    session: [u8; 32],
    portfolio_id: u64,
    account_id: String,
    history: trading212::History,
) -> Result<ImportPreview, ApiError> {
    let mut connection = state.pool.acquire().await?;
    let review = reconciliation::reconcile(
        &mut connection,
        portfolio_id,
        &account_id,
        &history.dividends,
    )
    .await?;
    let mut sample: Vec<_> = review.pending.values().collect();
    sample.sort_unstable_by(|a, b| {
        b.date
            .cmp(&a.date)
            .then_with(|| a.source_id.cmp(&b.source_id))
    });
    let sample = sample
        .into_iter()
        .take(SAMPLE_SIZE)
        .map(PreviewPayment::from)
        .collect();
    let mut possible_duplicates: Vec<_> = review
        .possible
        .values()
        .map(|possible| DuplicatePreview {
            payment: PreviewPayment::from(&possible.payment),
            candidates: possible
                .candidates
                .iter()
                .map(PreviewPayment::from)
                .collect(),
        })
        .collect();
    possible_duplicates.sort_unstable_by(|a, b| {
        b.payment
            .date
            .cmp(&a.payment.date)
            .then_with(|| a.payment.source_id.cmp(&b.payment.source_id))
    });
    let mut response = ImportPreview {
        preview_id: None,
        new_payments: review.pending.len(),
        already_recorded: review.already_recorded,
        missing_gross: history.missing_gross,
        conflicts: review.conflicts,
        matches: review.matches.len(),
        sample,
        possible_duplicates,
    };
    let mut drafts = state
        .dividend_imports
        .drafts
        .lock()
        .map_err(|_| ApiError::internal())?;
    drafts.retain(|_, draft| draft.created.elapsed() < PREVIEW_TTL);
    drafts.remove(&session);
    if response.new_payments > 0 || !review.matches.is_empty() || !review.possible.is_empty() {
        if drafts.len() >= MAX_DRAFTS {
            return Err(ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "Dividend previews are busy. Try again shortly.",
            ));
        }
        let mut id = [0; 24];
        getrandom::fill(&mut id).map_err(|_| ApiError::internal())?;
        let id = hex::encode(id);
        response.preview_id = Some(id.clone());
        drafts.insert(
            session,
            Draft {
                id,
                created: Instant::now(),
                portfolio_id,
                account_id,
                // Recheck the entire preview period on apply, including already recorded payments.
                payments: Arc::new(history.dividends),
                approved_new: review.pending.into_keys().collect(),
                review_candidates: review
                    .possible
                    .into_iter()
                    .map(|(id, possible)| {
                        (
                            id,
                            possible
                                .candidates
                                .into_iter()
                                .map(|candidate| candidate.source_id)
                                .collect(),
                        )
                    })
                    .collect(),
            },
        );
    }
    Ok(response)
}

fn valid_credential(value: &str) -> bool {
    value.len() <= 1024 && value.bytes().all(|byte| byte.is_ascii_graphic())
}

pub(super) async fn apply(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<ApplyRequest>,
) -> Result<Json<ApplyResult>, ApiError> {
    let owner = owner(&state, &headers).await?;
    let session = session_hash(&headers).ok_or_else(ApiError::sign_in)?;
    let draft = {
        let mut drafts = state
            .dividend_imports
            .drafts
            .lock()
            .map_err(|_| ApiError::internal())?;
        drafts.retain(|_, draft| draft.created.elapsed() < PREVIEW_TTL);
        drafts
            .get(&session)
            .filter(|draft| {
                draft.id == request.preview_id && draft.portfolio_id == owner.portfolio_id
            })
            .cloned()
            .ok_or_else(|| {
                ApiError::new(
                    StatusCode::CONFLICT,
                    "This preview has expired. Preview the import again.",
                )
            })?
    };

    let mut tx = state.pool.begin().await?;
    let account_id = super::positive_id(&draft.account_id)?;
    sqlx::query_scalar::<_, u64>(
        "SELECT id FROM tracked_accounts WHERE portfolio_id = ? AND id = ? FOR UPDATE",
    )
    .bind(owner.portfolio_id)
    .bind(account_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(dividends::record_error)?
    .ok_or_else(|| invalid("Choose a platform from this Worthly portfolio."))?;
    let mut review = reconciliation::reconcile(
        &mut tx,
        owner.portfolio_id,
        &draft.account_id,
        &draft.payments,
    )
    .await?;
    let mut selected = HashSet::new();
    let mut manually_new = Vec::new();
    for (id, decision) in request.decisions {
        let expected = draft
            .review_candidates
            .get(&id)
            .ok_or_else(|| invalid("Choose matches from this dividend preview."))?;
        let possible = review
            .possible
            .remove(&id)
            .filter(|possible| {
                possible
                    .candidates
                    .iter()
                    .map(|candidate| &candidate.source_id)
                    .eq(expected)
            })
            .ok_or_else(|| {
                ApiError::new(
                    StatusCode::CONFLICT,
                    "A possible match changed. Preview the import again before deciding.",
                )
            })?;
        match decision {
            DuplicateDecision::KeepSeparate => manually_new.push(possible.payment),
            DuplicateDecision::Match { recorded_source_id } => {
                if !expected.contains(&recorded_source_id)
                    || !selected.insert(recorded_source_id.clone())
                {
                    return Err(invalid("Each saved dividend can be matched to only one Trading 212 payment from this preview."));
                }
                review.matches.push(reconciliation::Link::new(
                    &possible.payment,
                    recorded_source_id,
                ));
                review.already_recorded += 1;
            }
        }
    }
    let mut needs_review = review.possible.len();
    for (id, payment) in review.pending {
        if draft.approved_new.contains(&id) {
            manually_new.push(payment);
        } else {
            needs_review += 1;
        }
    }
    let inserted = dividends::record_in(&mut tx, owner.portfolio_id, manually_new)
        .await?
        .inserted;
    reconciliation::save_links(&mut tx, owner.portfolio_id, account_id, review.matches).await?;
    tx.commit().await.map_err(dividends::record_error)?;

    if let Ok(mut drafts) = state.dividend_imports.drafts.lock() {
        if drafts
            .get(&session)
            .is_some_and(|current| current.id == draft.id)
        {
            drafts.remove(&session);
        }
    }
    if let Ok(mut fetches) = state.dividend_imports.fetches.lock() {
        if fetches.get(&session).is_some_and(|fetch| {
            matches!(&*fetch.state.borrow(), FetchState::Finished(_, Ok(preview))
                if preview.preview_id.as_deref() == Some(&draft.id))
        }) {
            fetches.remove(&session);
        }
    }
    Ok(Json(ApplyResult {
        inserted,
        already_recorded: review.already_recorded,
        needs_review,
        conflicts: review.conflicts,
    }))
}
