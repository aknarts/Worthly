use crate::dividends::DividendInput;
use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use std::{
    collections::HashSet,
    future::Future,
    time::{Duration, Instant},
};
use trading212::{
    error::{ConfiguredClientError, Error},
    models::dividend_history::{DividendHistoryItem, DividendHistoryPage},
    ConfiguredClient, DividendHistoryRequest, RateLimit, Target,
};

const HISTORY_PATH: &str = "equity/history/dividends";
const PAGE_LIMIT: usize = 1024 * 1024;
const MAX_PAGES: usize = 100;
const MAX_RATE_RETRIES: usize = 5;

#[derive(Clone, Copy, Default)]
pub struct Progress {
    pub pages: usize,
    pub retry_at: Option<Instant>,
}

#[derive(Clone, Copy)]
pub enum Environment {
    Live,
    Demo,
}

impl Environment {
    pub(super) fn from_demo(demo: bool) -> Self {
        if demo {
            Self::Demo
        } else {
            Self::Live
        }
    }

    fn target(self) -> Target {
        match self {
            Self::Live => Target::Live,
            Self::Demo => Target::Demo,
        }
    }

    pub(super) fn source_prefix(self) -> &'static str {
        match self {
            Self::Live => "trading212:",
            Self::Demo => "trading212-demo:",
        }
    }
}

pub struct History {
    pub dividends: Vec<DividendInput>,
    pub missing_gross: usize,
}

type PageResponse = (
    Result<DividendHistoryPage, ConfiguredClientError>,
    Option<RateLimit>,
);

fn configured_client(
    environment: Environment,
    key: &str,
    secret: Option<&str>,
) -> Result<ConfiguredClient, &'static str> {
    let http = reqwest::Client::builder()
        .https_only(true)
        .use_rustls_tls()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| "Could not initialize the Trading 212 client.")?;
    match secret {
        Some(secret) => ConfiguredClient::new_with_credentials(
            http,
            key,
            secret,
            environment.target(),
            PAGE_LIMIT,
        ),
        None => ConfiguredClient::new(http, key, environment.target(), PAGE_LIMIT),
    }
    .map_err(history_error)
}

pub async fn history(
    environment: Environment,
    key: &str,
    secret: Option<&str>,
    account_id: &str,
    from: Option<NaiveDate>,
    through: Option<NaiveDate>,
    progress: impl Fn(Progress) + Sync,
) -> Result<History, &'static str> {
    let client = configured_client(environment, key, secret)?;
    collect_history(
        environment.source_prefix(),
        account_id,
        from,
        through,
        &progress,
        |next| {
            let client = &client;
            async move {
                let request = match next.as_deref() {
                    Some(path) => DividendHistoryRequest::Next(path),
                    None => DividendHistoryRequest::First {
                        limit: Some(50),
                        ticker: None,
                    },
                };
                let page = client.get_dividend_history_page(request).await;
                (page, client.rate_limit("GET", HISTORY_PATH))
            }
        },
    )
    .await
}

async fn collect_history<F>(
    source_prefix: &str,
    account_id: &str,
    from: Option<NaiveDate>,
    through: Option<NaiveDate>,
    progress: &(impl Fn(Progress) + Sync),
    mut get: impl FnMut(Option<String>) -> F + Send,
) -> Result<History, &'static str>
where
    F: Future<Output = PageResponse> + Send,
{
    let mut next = None;
    let mut seen = HashSet::new();
    let mut dividends = Vec::new();
    let mut missing_gross = 0;
    for pages in 0..MAX_PAGES {
        let mut retries = MAX_RATE_RETRIES;
        let (page, rate) = loop {
            let (page, rate) = get(next.clone()).await;
            match page {
                Ok(page) => break (page, rate),
                Err(ConfiguredClientError::Api(Error::Limit)) if retries > 0 => {
                    retries -= 1;
                    wait_for_page(reset_delay(rate), pages, true, progress).await?;
                }
                Err(error) => return Err(history_error(error)),
            }
        };
        if page.items.len() > 50 {
            return Err("Trading 212 returned a dividend page larger than expected.");
        }
        let mut last_date = None;
        for item in page.items {
            let paid_on = item.paid_on.date();
            let date = NaiveDate::from_ymd_opt(
                paid_on.year(),
                paid_on.month() as u32,
                u32::from(paid_on.day()),
            )
            .filter(|date| (1000..=9999).contains(&date.year()))
            .ok_or("Trading 212 returned an invalid payment date.")?;
            last_date = Some(date);
            if from.is_some_and(|from| date < from) || through.is_some_and(|through| date > through)
            {
                continue;
            }
            match into_dividend(item, source_prefix, account_id, date)? {
                Some(dividend) => dividends.push(dividend),
                None => missing_gross += 1,
            }
        }
        let pages = pages + 1;
        progress(Progress {
            pages,
            retry_at: None,
        });
        // History is newest first, and payments on the From date can span pages.
        let past_from = last_date.zip(from).is_some_and(|(date, from)| date < from);
        let path = match page.next_page_path {
            Some(path) if !past_from => path,
            _ => {
                return Ok(History {
                    dividends,
                    missing_gross,
                });
            }
        };
        if pages == MAX_PAGES || !seen.insert(path.clone()) {
            break;
        }
        next = Some(path);
        let exhausted =
            rate.is_some_and(|limit| limit.remaining == Some(0) || limit.retry_after().is_some());
        let delay = if exhausted {
            reset_delay(rate)
        } else {
            page_delay(rate)
        };
        wait_for_page(delay, pages, exhausted, progress).await?;
    }
    Err("Trading 212 dividend pagination did not finish.")
}

fn reset_delay(rate: Option<RateLimit>) -> Duration {
    rate.and_then(|limit| {
        limit.retry_after().or_else(|| {
            if limit.retry_at.is_some() {
                Some(Duration::from_secs(1))
            } else {
                limit.period
            }
        })
    })
    .unwrap_or(Duration::from_secs(60))
    .max(Duration::from_secs(1))
}

fn page_delay(rate: Option<RateLimit>) -> Duration {
    let seconds = rate
        .and_then(|limit| limit.period.zip(limit.limit.filter(|limit| *limit != 0)))
        .map_or(3, |(period, limit)| period.as_secs().div_ceil(limit).max(1));
    Duration::from_secs(seconds)
}

async fn wait_for_page(
    delay: Duration,
    pages: usize,
    rate_limited: bool,
    progress: &impl Fn(Progress),
) -> Result<(), &'static str> {
    if delay > Duration::from_secs(15 * 60) {
        return Err("Trading 212 requested a long cooldown. Try this preview again later.");
    }
    if rate_limited {
        progress(Progress {
            pages,
            retry_at: Some(Instant::now() + delay),
        });
    }
    tokio::time::sleep(delay).await;
    if rate_limited {
        progress(Progress {
            pages,
            retry_at: None,
        });
    }
    Ok(())
}

fn history_error(error: ConfiguredClientError) -> &'static str {
    match error {
        ConfiguredClientError::Api(Error::Token) => "Trading 212 rejected the credentials.",
        ConfiguredClientError::Api(Error::Scope) => {
            "Trading 212 requires access to dividend history."
        }
        ConfiguredClientError::Api(Error::Limit) => "Trading 212 is rate limited. Try again later.",
        ConfiguredClientError::Api(Error::Timeout) => {
            "Trading 212 took too long to return a dividend page."
        }
        ConfiguredClientError::Api(Error::Malformed) => {
            "Trading 212 rejected the dividend page request."
        }
        ConfiguredClientError::Api(Error::SerdeJson(_)) => {
            "Trading 212 returned an invalid dividend page."
        }
        ConfiguredClientError::Api(Error::TooLarge)
        | ConfiguredClientError::ResponseTooLarge { .. } => {
            "Trading 212 returned a dividend page larger than expected."
        }
        ConfiguredClientError::Transport => "Could not reach Trading 212.",
        _ => "Trading 212 could not return dividend history.",
    }
}

fn into_dividend(
    item: DividendHistoryItem,
    source_prefix: &str,
    account_id: &str,
    date: NaiveDate,
) -> Result<Option<DividendInput>, &'static str> {
    let currency = item
        .instrument
        .and_then(|instrument| instrument.currency)
        .or(item.ticker_currency);
    let (Some(per_share), Some(quantity), Some(currency)) =
        (item.gross_amount_per_share, item.quantity, currency)
    else {
        return Ok(None);
    };
    let currency = match currency.as_str() {
        "GBp" => "GBX".to_owned(),
        _ if currency.len() == 3 && currency.bytes().all(|b| b.is_ascii_uppercase()) => currency,
        _ => return Err("Trading 212 returned an invalid instrument currency."),
    };
    let source_id = format!("{source_prefix}{}", item.reference);
    if !valid_text(&item.reference, 191 - source_prefix.len()) || !valid_text(&item.ticker, 64) {
        return Err("Trading 212 returned an invalid dividend reference or ticker.");
    }
    let amount = exact_product(per_share, quantity)
        .ok_or("A Trading 212 gross amount exceeds Worthly's decimal precision.")?;
    Ok(Some(DividendInput {
        account_id: account_id.to_owned(),
        source_id,
        ticker: item.ticker,
        date: date.to_string(),
        amount: amount.normalize().to_string(),
        currency,
        tax: None,
        tax_currency: None,
    }))
}

fn valid_text(value: &str, max_chars: usize) -> bool {
    !value.is_empty()
        && value.trim() == value
        && value.chars().count() <= max_chars
        && !value.chars().any(char::is_control)
}

fn exact_product(a: Decimal, b: Decimal) -> Option<Decimal> {
    let mut product = a.mantissa().checked_mul(b.mantissa())?;
    let mut scale = a.scale() + b.scale();
    while scale > 0 && product % 10 == 0 {
        product /= 10;
        scale -= 1;
    }
    Decimal::try_from_i128_with_scale(product, scale).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{future::ready, sync::Mutex, time::SystemTime};

    fn quick_rate() -> RateLimit {
        let mut rate = RateLimit::default();
        rate.limit = Some(1);
        rate.period = Some(Duration::from_secs(1));
        rate
    }

    #[test]
    fn uses_the_sdk_cooldown_before_falling_back_to_the_quota_period() {
        let mut rate = quick_rate();
        rate.retry_at = Some((SystemTime::now() + Duration::from_secs(20)).into());
        assert!(reset_delay(Some(rate)) > Duration::from_secs(19));
        rate.retry_at = None;
        assert_eq!(reset_delay(Some(rate)), Duration::from_secs(1));
        assert_eq!(reset_delay(None), Duration::from_secs(60));
    }

    #[tokio::test]
    async fn retries_the_full_cursor_and_stops_after_the_inclusive_from_date() {
        const NEXT: &str = "https://live.trading212.com/api/v0/equity/history/dividends?limit=50&cursor=42&timestamp=123";
        let first = serde_json::from_str::<DividendHistoryPage>(&format!(
            r#"{{
            "items": [{{"reference":"test-1", "paidOn":"2026-01-02T00:01:00+02:00",
                "ticker":"SYN_US_EQ", "currency":"CZK", "amount":123, "type":"ORDINARY",
                "instrument":{{"currency":"USD"}}, "grossAmountPerShare":0.1234567890123456789,
                "quantity":2.5e0}}],
            "nextPagePath":"{NEXT}"
        }}"#
        ))
        .unwrap();
        let second = serde_json::from_str::<DividendHistoryPage>(r#"{
            "items": [{"reference":"test-2", "paidOn":"2026-01-02T00:00:00+02:00",
                "ticker":"SYN_GB_EQ", "tickerCurrency":"GBp", "amount":6, "type":"ORDINARY", "grossAmountPerShare":3, "quantity":2},
                {"reference":"test-3", "paidOn":"2026-01-02T00:00:00+02:00", "ticker":"SYN_GB_EQ", "amount":6, "type":"ORDINARY"},
                {"reference":"test-4", "paidOn":"2026-01-01T00:00:00Z", "ticker":"SYN_GB_EQ", "amount":6, "type":"ORDINARY"}],
            "nextPagePath":"/api/v0/equity/history/dividends?limit=50&cursor=43"
        }"#).unwrap();
        let mut results = [Ok(first), Err(Error::Limit.into()), Ok(second)].into_iter();
        let mut requests = Vec::new();
        let progress = Mutex::new(Vec::new());
        let from = NaiveDate::from_ymd_opt(2026, 1, 2);
        let history = collect_history(
            "trading212:",
            "7",
            from,
            None,
            &|state| {
                progress
                    .lock()
                    .unwrap()
                    .push((state.pages, state.retry_at.is_some()))
            },
            |next| {
                requests.push(next);
                ready((
                    results.next().expect("unexpected dividend page request"),
                    Some(quick_rate()),
                ))
            },
        )
        .await
        .unwrap();
        assert_eq!(
            requests,
            [None, Some(NEXT.to_owned()), Some(NEXT.to_owned())]
        );
        assert_eq!(
            *progress.lock().unwrap(),
            [(1, false), (1, true), (1, false), (2, false)]
        );
        assert_eq!(history.missing_gross, 1);
        assert_eq!(history.dividends.len(), 2);
        let usd = &history.dividends[0];
        assert_eq!(usd.source_id, "trading212:test-1");
        assert_eq!(usd.account_id, "7");
        assert_eq!(usd.date, "2026-01-02");
        assert_eq!(usd.amount, "0.30864197253086419725");
        assert_eq!(usd.currency, "USD");
        assert!(usd.tax.is_none() && usd.tax_currency.is_none());
        assert_eq!(history.dividends[1].date, "2026-01-02");
        assert_eq!(history.dividends[1].amount, "6");
        assert_eq!(history.dividends[1].currency, "GBX");
    }

    #[tokio::test]
    async fn sdk_rejects_external_continuations() {
        let client = configured_client(Environment::Live, "synthetic", None).unwrap();
        for path in [
            "//example.test/dividends",
            "http://live.trading212.com/api/v0/equity/history/dividends?limit=50",
        ] {
            assert!(matches!(
                client
                    .get_dividend_history_page(DividendHistoryRequest::Next(path))
                    .await,
                Err(ConfiguredClientError::Api(Error::Malformed))
            ));
        }
    }

    #[tokio::test]
    async fn rejects_repeated_continuations() {
        const NEXT: &str = "/api/v0/equity/history/dividends?limit=50&cursor=42";
        let mut requests = 0;
        let result = collect_history("trading212:", "7", None, None, &|_| {}, |_| {
            requests += 1;
            ready((
                Ok(DividendHistoryPage {
                    items: Vec::new(),
                    next_page_path: Some(NEXT.to_owned()),
                }),
                Some(quick_rate()),
            ))
        })
        .await;
        assert!(result.is_err());
        assert_eq!(requests, 2);
    }

    #[test]
    fn refuses_to_round_gross_payments() {
        let smallest = Decimal::try_from_i128_with_scale(1, 28).unwrap();
        assert!(exact_product(smallest, smallest).is_none());
    }
}
