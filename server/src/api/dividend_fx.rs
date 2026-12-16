use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use chrono::{Days, NaiveDate};
use rust_decimal::Decimal;
use sqlx::MySqlConnection;
use tokio::sync::Mutex;

use crate::{
    ecb_rates::{parse_history, ReferenceRates, ECB_HISTORY_URL},
    snapshots::ExchangeRate,
};

pub(super) const REPORTING_CURRENCY: &str = "CZK";

pub(super) struct SavedRates(HashMap<NaiveDate, Vec<ExchangeRate>>);

impl SavedRates {
    pub(super) async fn load(
        connection: &mut MySqlConnection,
        portfolio_id: u64,
    ) -> Result<Self, sqlx::Error> {
        let rates: Vec<ExchangeRate> = sqlx::query_as(
            "SELECT r.from_currency, r.to_currency, r.rate_date, r.rate
             FROM exchange_rates r JOIN snapshots s ON s.id = r.snapshot_id
             WHERE s.portfolio_id = ?
             ORDER BY s.snapshot_date DESC",
        )
        .bind(portfolio_id)
        .fetch_all(connection)
        .await?;

        let mut by_date = HashMap::<_, Vec<_>>::new();
        for rate in rates {
            by_date.entry(rate.rate_date).or_default().push(rate);
        }
        Ok(Self(by_date))
    }

    pub(super) fn quote(&self, date: NaiveDate, source: &str) -> Option<Decimal> {
        if source == REPORTING_CURRENCY {
            return Some(Decimal::ONE);
        }
        let rates = self.0.get(&date)?;
        let (source, unit) = quoted_currency(source);
        let direct = |from, to| {
            rates.iter().find_map(|rate| {
                let currencies = (rate.from_currency.code(), rate.to_currency.code());
                if currencies == (from, to) {
                    Some(rate.rate)
                } else if currencies == (to, from) {
                    Decimal::ONE.checked_div(rate.rate)
                } else {
                    None
                }
            })
        };

        direct(source, REPORTING_CURRENCY)
            .or_else(|| direct(source, "EUR")?.checked_mul(direct("EUR", REPORTING_CURRENCY)?))?
            .checked_div(unit)
    }
}

pub(super) fn reference_quote(
    history: &ReferenceRates,
    date: NaiveDate,
    source: &str,
) -> Option<Decimal> {
    let (source, unit) = quoted_currency(source);
    // Keep both legs on the same observation date within the preceding week.
    let earliest = date.checked_sub_days(Days::new(7))?;
    history.range(earliest..=date).rev().find_map(|(_, rates)| {
        let to = rates.get(REPORTING_CURRENCY)?;
        let from = if source == "EUR" {
            Decimal::ONE
        } else {
            *rates.get(source)?
        };
        to.checked_div(from)?.checked_div(unit)
    })
}

fn quoted_currency(source: &str) -> (&str, Decimal) {
    match source {
        "GBX" => ("GBP", Decimal::from(100)),
        _ => (source, Decimal::ONE),
    }
}

#[derive(Clone, Default)]
pub(super) struct ReferenceCache(Arc<Mutex<CachedHistory>>);

#[derive(Default)]
struct CachedHistory {
    rates: Option<Arc<ReferenceRates>>,
    refresh_after: Option<Instant>,
}

impl ReferenceCache {
    pub(super) async fn load(&self) -> Option<Arc<ReferenceRates>> {
        let mut cache = self.0.lock().await;
        if cache
            .refresh_after
            .is_none_or(|refresh| Instant::now() >= refresh)
        {
            match fetch_history().await {
                Some(rates) => {
                    cache.rates = Some(Arc::new(rates));
                    cache.refresh_after = Some(Instant::now() + Duration::from_secs(6 * 60 * 60));
                }
                None => cache.refresh_after = Some(Instant::now() + Duration::from_secs(120)),
            }
        }
        cache.rates.clone()
    }
}

async fn fetch_history() -> Option<ReferenceRates> {
    const MAX_BYTES: usize = 24 * 1024 * 1024;
    let client = reqwest::Client::builder()
        .use_rustls_tls()
        .timeout(Duration::from_secs(10))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let mut response = client
        .get(ECB_HISTORY_URL)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let mut xml = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if xml.len() + chunk.len() > MAX_BYTES {
            return None;
        }
        xml.extend_from_slice(&chunk);
    }
    parse_history(std::str::from_utf8(&xml).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshots::Currency;

    #[test]
    fn uses_same_day_saved_pairs_for_cross_rates() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 3).unwrap();
        let rate = |to_currency, rate| ExchangeRate {
            from_currency: Currency::Eur,
            to_currency,
            rate_date: date,
            rate: Decimal::from(rate),
        };
        let rates = SavedRates(HashMap::from([(
            date,
            vec![rate(Currency::Usd, 2), rate(Currency::Czk, 26)],
        )]));
        assert_eq!(rates.quote(date, "USD"), Some(Decimal::from(13)));
        assert_eq!(rates.quote(date, "EUR"), Some(Decimal::from(26)));
        assert_eq!(rates.quote(date.succ_opt().unwrap(), "USD"), None);
    }

    #[test]
    fn uses_prior_reference_rates_without_looking_forward_or_using_stale_rates() {
        let rates = parse_history(r#"<Cube>
            <Cube time='2025-01-03'><Cube currency='USD' rate='2'/><Cube currency='CZK' rate='26'/><Cube currency='GBP' rate='1'/></Cube>
            <Cube time='2025-01-06'><Cube currency='USD' rate='3'/><Cube currency='CZK' rate='24'/></Cube>
        </Cube>"#).unwrap();

        let date = |day| NaiveDate::from_ymd_opt(2025, 1, day).unwrap();
        assert_eq!(
            reference_quote(&rates, date(5), "USD"),
            Some(Decimal::from(13))
        );
        assert_eq!(
            reference_quote(&rates, date(6), "USD"),
            Some(Decimal::from(8))
        );
        assert_eq!(
            reference_quote(&rates, date(6), "GBX"),
            Some(Decimal::new(26, 2))
        );
        assert_eq!(reference_quote(&rates, date(2), "USD"), None);
        assert_eq!(reference_quote(&rates, date(15), "USD"), None);
        assert_eq!(reference_quote(&rates, date(6), "ZZZ"), None);
    }
}
