use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use sqlx::{MySql, MySqlConnection, Transaction};

use super::{amount, invalid, owner, parse_date, positive_id, ApiError, AppState};
use crate::dividends::{
    DividendInput, DividendPage, DividendQuery, DividendRecord, RecordDividends, RecordedDividends,
};

const PAGE_SIZE: usize = 100;
const MAX_BATCH_SIZE: usize = 100;

#[derive(PartialEq, sqlx::FromRow)]
struct Payment {
    paid_on: NaiveDate,
    ticker: String,
    amount: Decimal,
    currency: String,
    tax: Option<Decimal>,
    tax_currency: Option<String>,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: u64,
    account_id: u64,
    source_id: String,
    platform: String,
    #[sqlx(flatten)]
    payment: Payment,
}

impl From<Row> for DividendRecord {
    fn from(row: Row) -> Self {
        Self {
            id: row.id.to_string(),
            platform: row.platform,
            payment: DividendInput {
                account_id: row.account_id.to_string(),
                source_id: row.source_id,
                date: row.payment.paid_on.to_string(),
                ticker: row.payment.ticker,
                amount: row.payment.amount.normalize().to_string(),
                currency: row.payment.currency,
                tax: row.payment.tax.map(|tax| tax.normalize().to_string()),
                tax_currency: row.payment.tax_currency,
            },
        }
    }
}

pub(super) async fn browser_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<DividendQuery>,
) -> Result<Json<DividendPage>, ApiError> {
    let owner = owner(&state, &headers).await?;
    let mut connection = state.pool.acquire().await?;
    Ok(Json(
        list(&mut connection, owner.portfolio_id, query).await?,
    ))
}

pub(super) async fn list(
    connection: &mut MySqlConnection,
    portfolio_id: u64,
    query: DividendQuery,
) -> Result<DividendPage, ApiError> {
    let from = query.from.as_deref().map(parse_date).transpose()?;
    let through = query.through.as_deref().map(parse_date).transpose()?;
    if from.zip(through).is_some_and(|(start, end)| start > end) {
        return Err(invalid("The start date must be on or before the end date."));
    }
    let account_id = query.account_id.as_deref().map(positive_id).transpose()?;
    let (before_date, before_id) = if let Some(cursor) = query.before {
        let (date, id) = cursor.split_once(':').ok_or_else(invalid_cursor)?;
        (
            Some(parse_date(date).map_err(|_| invalid_cursor())?),
            Some(positive_id(id).map_err(|_| invalid_cursor())?),
        )
    } else {
        (None, None)
    };

    let mut rows: Vec<Row> = sqlx::query_as(
        "SELECT d.id, d.account_id, d.source_id, a.name AS platform,
                d.paid_on, d.ticker, d.amount, d.currency, d.tax, d.tax_currency
         FROM dividends d
         JOIN tracked_accounts a ON a.portfolio_id = d.portfolio_id AND a.id = d.account_id
         WHERE d.portfolio_id = ?
           AND (? IS NULL OR d.paid_on >= ?)
           AND (? IS NULL OR d.paid_on <= ?)
           AND (? IS NULL OR d.account_id = ?)
           AND (? IS NULL OR d.paid_on < ? OR (d.paid_on = ? AND d.id < ?))
         ORDER BY d.paid_on DESC, d.id DESC LIMIT ?",
    )
    .bind(portfolio_id)
    .bind(from)
    .bind(from)
    .bind(through)
    .bind(through)
    .bind(account_id)
    .bind(account_id)
    .bind(before_date)
    .bind(before_date)
    .bind(before_date)
    .bind(before_id)
    .bind((PAGE_SIZE + 1) as u32)
    .fetch_all(connection)
    .await?;
    let next_before = (rows.len() > PAGE_SIZE).then(|| {
        let last = &rows[PAGE_SIZE - 1];
        format!("{}:{}", last.payment.paid_on, last.id)
    });
    rows.truncate(PAGE_SIZE);
    Ok(DividendPage {
        dividends: rows.into_iter().map(DividendRecord::from).collect(),
        next_before,
    })
}

pub(super) async fn record(
    mut tx: Transaction<'_, MySql>,
    portfolio_id: u64,
    request: RecordDividends,
) -> Result<RecordedDividends, ApiError> {
    if !(1..=MAX_BATCH_SIZE).contains(&request.dividends.len()) {
        return Err(invalid("Supply between 1 and 100 dividend payments."));
    }
    let result = record_in(&mut tx, portfolio_id, request.dividends).await?;
    tx.commit().await.map_err(record_error)?;
    Ok(result)
}

pub(super) async fn record_in(
    connection: &mut MySqlConnection,
    portfolio_id: u64,
    dividends: Vec<DividendInput>,
) -> Result<RecordedDividends, ApiError> {
    let count = dividends.len();
    let mut payments = dividends
        .into_iter()
        .map(parse_payment)
        .collect::<Result<Vec<_>, _>>()?;
    // Use the same key order for overlapping batches.
    payments.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
    if payments.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return Err(invalid(
            "Supply each account and dividend source ID only once per batch.",
        ));
    }

    let mut inserted = 0;
    for ((account_id, source_id), payment) in payments {
        let result = sqlx::query(
            "INSERT INTO dividends
             (portfolio_id, account_id, source_id, paid_on, ticker, amount, currency, tax, tax_currency)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(portfolio_id)
        .bind(account_id)
        .bind(&source_id)
        .bind(payment.paid_on)
        .bind(&payment.ticker)
        .bind(payment.amount)
        .bind(&payment.currency)
        .bind(payment.tax)
        .bind(&payment.tax_currency)
        .execute(&mut *connection)
        .await;
        match result {
            Ok(_) => inserted += 1,
            Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
                let saved: Payment = sqlx::query_as(
                    "SELECT paid_on, ticker, amount, currency, tax, tax_currency FROM dividends
                     WHERE portfolio_id = ? AND account_id = ? AND source_id = ? FOR SHARE",
                )
                .bind(portfolio_id)
                .bind(account_id)
                .bind(&source_id)
                .fetch_one(&mut *connection)
                .await
                .map_err(record_error)?;
                if saved != payment {
                    return Err(ApiError::new(
                        StatusCode::CONFLICT,
                        "A dividend source ID already exists with different details. Review the saved payment before retrying.",
                    ));
                }
            }
            Err(error) => return Err(record_error(error)),
        }
    }
    Ok(RecordedDividends {
        inserted,
        already_recorded: count - inserted,
    })
}

fn parse_payment(input: DividendInput) -> Result<((u64, String), Payment), ApiError> {
    text_field(
        &input.source_id,
        191,
        "Supply a dividend source ID of up to 191 characters.",
    )?;
    text_field(&input.ticker, 64, "Supply a ticker of up to 64 characters.")?;
    currency(&input.currency)?;
    if input.tax.is_some() != input.tax_currency.is_some() {
        return Err(invalid(
            "Supply both withholding fields or omit both if unknown.",
        ));
    }
    if let Some(code) = &input.tax_currency {
        currency(code)?;
    }
    Ok((
        (positive_id(&input.account_id)?, input.source_id),
        Payment {
            paid_on: parse_date(&input.date)?,
            ticker: input.ticker,
            amount: amount(&input.amount)?,
            currency: input.currency,
            tax: input.tax.as_deref().map(amount).transpose()?,
            tax_currency: input.tax_currency,
        },
    ))
}

fn text_field(value: &str, max_chars: usize, message: &'static str) -> Result<(), ApiError> {
    if value.is_empty()
        || value.trim() != value
        || value.chars().count() > max_chars
        || value.chars().any(char::is_control)
    {
        return Err(invalid(message));
    }
    Ok(())
}

fn currency(value: &str) -> Result<(), ApiError> {
    if value.len() != 3 || !value.bytes().all(|byte| byte.is_ascii_uppercase()) {
        return Err(invalid(
            "Use three uppercase letters for each currency code.",
        ));
    }
    Ok(())
}

fn invalid_cursor() -> ApiError {
    invalid("Use the next_before cursor returned by the dividend list.")
}

pub(super) fn record_error(error: sqlx::Error) -> ApiError {
    match error.as_database_error() {
        Some(db) if db.is_foreign_key_violation() => {
            invalid("Every dividend must belong to a platform in this portfolio.")
        }
        Some(db) if matches!(db.code().as_deref(), Some("1205" | "1213")) => ApiError::new(
            StatusCode::CONFLICT,
            "Another write overlapped this batch. Retry with the same source IDs.",
        ),
        _ => error.into(),
    }
}
