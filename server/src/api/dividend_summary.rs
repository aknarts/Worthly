use std::collections::{BTreeMap, HashMap};

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use serde::Serialize;

use super::{
    dividend_fx::{reference_quote, SavedRates, REPORTING_CURRENCY},
    owner, ApiError, AppState,
};

const TICKER_LIMIT: usize = 10;
const MONTH_LABELS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[derive(Default)]
struct SummaryTotals {
    all: Totals,
    years: BTreeMap<i32, Totals>,
}

#[derive(Default)]
struct Totals {
    gross: Option<Decimal>,
    timeline: BTreeMap<i32, Option<Decimal>>,
    tickers: HashMap<String, Decimal>,
    missing_rates: usize,
}

impl Totals {
    fn include(
        &mut self,
        bucket: i32,
        ticker: &str,
        amount: Option<Decimal>,
    ) -> Result<(), ApiError> {
        let total = self.timeline.entry(bucket).or_default();
        if let Some(amount) = amount {
            add(self.gross.get_or_insert(Decimal::ZERO), amount)?;
            add(total.get_or_insert(Decimal::ZERO), amount)?;
            add(self.tickers.entry(ticker.to_owned()).or_default(), amount)?;
        } else {
            self.missing_rates += 1;
        }
        Ok(())
    }

    fn into_period(self, year: Option<i32>) -> Period {
        let timeline = if year.is_some() {
            let first = *self
                .timeline
                .first_key_value()
                .expect("year with payments")
                .0;
            let last = *self
                .timeline
                .last_key_value()
                .expect("year with payments")
                .0;
            (first..=last)
                .map(|month| {
                    let amount = self
                        .timeline
                        .get(&month)
                        .copied()
                        .unwrap_or(Some(Decimal::ZERO));
                    Point::new(MONTH_LABELS[(month - 1) as usize].into(), amount)
                })
                .collect()
        } else {
            self.timeline
                .into_iter()
                .map(|(year, amount)| Point::new(year.to_string(), amount))
                .collect()
        };

        let mut tickers: Vec<_> = self.tickers.into_iter().collect();
        tickers.sort_unstable_by(|(left_ticker, left_amount), (right_ticker, right_amount)| {
            right_amount
                .cmp(left_amount)
                .then_with(|| left_ticker.cmp(right_ticker))
        });
        let tickers = tickers
            .into_iter()
            .take(TICKER_LIMIT)
            .map(|(ticker, amount)| Point::new(ticker, Some(amount)))
            .collect();

        Period {
            year,
            gross: self.gross.map(display_amount),
            missing_rates: self.missing_rates,
            timeline,
            tickers,
        }
    }
}

#[derive(Serialize)]
pub(super) struct DividendSummary {
    currency: &'static str,
    periods: Vec<Period>,
}

#[derive(Serialize)]
struct Period {
    year: Option<i32>,
    gross: Option<String>,
    missing_rates: usize,
    timeline: Vec<Point>,
    tickers: Vec<Point>,
}

#[derive(Serialize)]
struct Point {
    label: String,
    amount: Option<String>,
}

impl Point {
    fn new(label: String, amount: Option<Decimal>) -> Self {
        Self {
            label,
            amount: amount.map(display_amount),
        }
    }
}

pub(super) async fn browser_summary(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<DividendSummary>, ApiError> {
    let owner = owner(&state, &headers).await?;
    let mut tx = state.pool.begin().await?;
    let payments: Vec<(String, NaiveDate, String, Decimal)> = sqlx::query_as(
        "SELECT currency, paid_on, ticker, amount FROM dividends WHERE portfolio_id = ?",
    )
    .bind(owner.portfolio_id)
    .fetch_all(&mut *tx)
    .await?;
    if payments.is_empty() {
        return Ok(Json(DividendSummary {
            currency: REPORTING_CURRENCY,
            periods: Vec::new(),
        }));
    }

    let saved = SavedRates::load(&mut tx, owner.portfolio_id).await?;
    tx.commit().await?;

    let payments: Vec<_> = payments
        .into_iter()
        .map(|(currency, date, ticker, amount)| {
            let rate = if amount.is_zero() {
                Some(Decimal::ONE)
            } else {
                saved.quote(date, &currency)
            };
            (currency, date, ticker, amount, rate)
        })
        .collect();
    let reference = if payments.iter().any(|payment| payment.4.is_none()) {
        state.dividend_reference_rates.load().await
    } else {
        None
    };

    let mut totals = SummaryTotals::default();
    for (currency, date, ticker, amount, saved_rate) in payments {
        let rate = saved_rate.or_else(|| reference_quote(reference.as_deref()?, date, &currency));
        let converted = rate
            .map(|rate| amount.checked_mul(rate).ok_or_else(unsupported_total))
            .transpose()?;
        totals.all.include(date.year(), &ticker, converted)?;
        totals.years.entry(date.year()).or_default().include(
            date.month() as i32,
            &ticker,
            converted,
        )?;
    }

    let mut periods = vec![totals.all.into_period(None)];
    periods.extend(
        totals
            .years
            .into_iter()
            .rev()
            .map(|(year, totals)| totals.into_period(Some(year))),
    );
    Ok(Json(DividendSummary {
        currency: REPORTING_CURRENCY,
        periods,
    }))
}

fn display_amount(amount: Decimal) -> String {
    amount.round_dp(2).normalize().to_string()
}

fn unsupported_total() -> ApiError {
    ApiError::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        "A dividend total exceeds the supported amount.",
    )
}

fn add(total: &mut Decimal, amount: Decimal) -> Result<(), ApiError> {
    *total = total.checked_add(amount).ok_or_else(unsupported_total)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_months_without_payments_from_payments_without_rates() {
        let mut totals = Totals::default();
        assert!(totals.include(1, "SYN", Some(Decimal::new(575, 2))).is_ok());
        assert!(totals.include(3, "SYN", None).is_ok());
        assert!(totals.include(4, "SYN", Some(Decimal::new(425, 2))).is_ok());
        let period = totals.into_period(Some(2025));
        assert_eq!(period.gross.as_deref(), Some("10"));
        assert_eq!(period.missing_rates, 1);
        assert_eq!(period.timeline[1].amount.as_deref(), Some("0"));
        assert_eq!(period.timeline[2].amount, None);
    }
}
