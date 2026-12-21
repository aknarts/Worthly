use chrono::Days;
use rust_decimal::{Decimal, RoundingStrategy};
use sha2::{Digest, Sha256};
use sqlx::MySqlConnection;
use std::collections::{btree_map::Entry, BTreeMap, HashMap, HashSet};

use super::super::{dividends, parse_date, positive_id, ApiError};
use crate::dividends::{DividendInput, DividendQuery};
use axum::http::StatusCode;

const WORKBOOK_PREFIX: &str = "investment-ods:dividend-data:row:";

#[derive(sqlx::FromRow)]
pub(super) struct Link {
    pub source_id: String,
    pub recorded_source_id: String,
    fingerprint: Vec<u8>,
}

impl Link {
    pub fn new(payment: &DividendInput, recorded_source_id: String) -> Self {
        Self {
            source_id: payment.source_id.clone(),
            recorded_source_id,
            fingerprint: fingerprint(payment).to_vec(),
        }
    }
}

fn fingerprint(payment: &DividendInput) -> [u8; 32] {
    // Length-prefix fields so the identity stays unambiguous if a ticker contains punctuation.
    let mut digest = Sha256::new();
    for field in [
        &payment.date,
        &payment.ticker,
        &payment.amount,
        &payment.currency,
    ] {
        digest.update((field.len() as u64).to_be_bytes());
        digest.update(field.as_bytes());
    }
    digest.finalize().into()
}

pub(super) struct PossibleDuplicate {
    pub payment: DividendInput,
    pub candidates: Vec<DividendInput>,
}

pub(super) struct Review {
    pub pending: BTreeMap<String, DividendInput>,
    pub matches: Vec<Link>,
    pub possible: BTreeMap<String, PossibleDuplicate>,
    pub already_recorded: usize,
    pub conflicts: usize,
}

pub(super) async fn reconcile(
    connection: &mut MySqlConnection,
    portfolio_id: u64,
    account_id: &str,
    payments: &[DividendInput],
) -> Result<Review, ApiError> {
    if payments.is_empty() {
        return compare(payments, Vec::new(), &[]);
    }
    let account = positive_id(account_id)?;
    let links = sqlx::query_as::<_, Link>(
        "SELECT source_id, recorded_source_id, fingerprint
        FROM dividend_source_links WHERE portfolio_id = ? AND account_id = ?",
    )
    .bind(portfolio_id)
    .bind(account)
    .fetch_all(&mut *connection)
    .await?;
    let mut before = None;
    let mut recorded = Vec::new();
    loop {
        let query = DividendQuery {
            account_id: Some(account_id.to_owned()),
            from: None,
            through: None,
            before,
        };
        let page = dividends::list(connection, portfolio_id, query).await?;
        recorded.extend(page.dividends.into_iter().map(|record| record.payment));
        let Some(next) = page.next_before else { break };
        before = Some(next);
    }
    compare(payments, recorded, &links)
}

pub(super) async fn save_links(
    connection: &mut MySqlConnection,
    portfolio_id: u64,
    account_id: u64,
    links: Vec<Link>,
) -> Result<(), ApiError> {
    for link in links {
        sqlx::query("INSERT INTO dividend_source_links (portfolio_id, account_id, source_id, recorded_source_id, fingerprint)
            VALUES (?, ?, ?, ?, ?)")
            .bind(portfolio_id).bind(account_id).bind(link.source_id).bind(link.recorded_source_id).bind(link.fingerprint)
            .execute(&mut *connection).await.map_err(dividends::record_error)?;
    }
    Ok(())
}

fn compare(
    payments: &[DividendInput],
    recorded: Vec<DividendInput>,
    links: &[Link],
) -> Result<Review, ApiError> {
    let mut review = Review {
        pending: BTreeMap::new(),
        matches: Vec::new(),
        possible: BTreeMap::new(),
        already_recorded: 0,
        conflicts: 0,
    };
    for payment in payments {
        match review.pending.entry(payment.source_id.clone()) {
            Entry::Vacant(entry) => {
                entry.insert(payment.clone());
            }
            Entry::Occupied(entry) if entry.get() == payment => {}
            Entry::Occupied(_) => {
                return Err(ApiError::new(
                    StatusCode::BAD_GATEWAY,
                    "Trading 212 returned a reference with conflicting payment details.",
                ))
            }
        }
    }

    let mut claimed: HashSet<_> = links
        .iter()
        .map(|link| link.recorded_source_id.clone())
        .collect();
    for link in links {
        if let Some(payment) = review.pending.remove(&link.source_id) {
            if fingerprint(&payment).as_slice() == link.fingerprint {
                review.already_recorded += 1;
            } else {
                review.conflicts += 1;
            }
        }
    }

    let mut legacy = BTreeMap::new();
    for saved in recorded {
        match review.pending.remove(&saved.source_id) {
            Some(candidate) if candidate == saved => review.already_recorded += 1,
            Some(_) => review.conflicts += 1,
            None if !claimed.contains(&saved.source_id)
                && !saved.source_id.starts_with("trading212:")
                && !saved.source_id.starts_with("trading212-demo:") =>
            {
                legacy.insert(saved.source_id.clone(), saved);
            }
            None => {}
        }
    }

    // Match exact amounts first. A workbook row can represent only one payment.
    for rounding in [false, true] {
        let matches = automatic_matches(
            review.pending.values(),
            legacy
                .values()
                .filter(|row| !claimed.contains(&row.source_id)),
            rounding,
        );
        for (incoming, saved) in matches {
            if let Some(payment) = review.pending.remove(&incoming) {
                claimed.insert(saved.clone());
                review.matches.push(Link::new(&payment, saved));
                review.already_recorded += 1;
            }
        }
    }

    let mut nearby: HashMap<_, Vec<_>> = HashMap::new();
    let mut same_amount: HashMap<_, Vec<_>> = HashMap::new();
    for saved in legacy
        .values()
        .filter(|row| !claimed.contains(&row.source_id))
    {
        nearby
            .entry((parse_date(&saved.date)?, review_symbol(&saved.ticker)))
            .or_default()
            .push(saved);
        for rounding in [false, true] {
            if rounding && !saved.source_id.starts_with(WORKBOOK_PREFIX) {
                continue;
            }
            if let Some(key) = review_amount(saved, rounding) {
                same_amount.entry((rounding, key)).or_default().push(saved);
            }
        }
    }
    let mut pending = BTreeMap::new();
    for (source_id, payment) in review.pending {
        let date = parse_date(&payment.date)?;
        let symbol = review_symbol(&payment.ticker);
        let mut candidates: Vec<_> = [
            Some(date),
            date.checked_sub_days(Days::new(1)),
            date.checked_add_days(Days::new(1)),
        ]
        .into_iter()
        .flatten()
        .flat_map(|date| nearby.get(&(date, symbol.clone())).into_iter().flatten())
        .copied()
        .collect();
        // A broker can rename a ticker. Same-day amounts can suggest a match for review.
        for rounding in [false, true] {
            if let Some(additional) =
                review_amount(&payment, rounding).and_then(|key| same_amount.get(&(rounding, key)))
            {
                for &candidate in additional {
                    if !candidates
                        .iter()
                        .any(|existing| existing.source_id == candidate.source_id)
                    {
                        candidates.push(candidate);
                    }
                }
            }
        }
        if candidates.is_empty() {
            pending.insert(source_id, payment);
        } else {
            review.possible.insert(
                source_id,
                PossibleDuplicate {
                    payment,
                    candidates: candidates.into_iter().cloned().collect(),
                },
            );
        }
    }
    review.pending = pending;
    Ok(review)
}

fn review_amount(row: &DividendInput, rounding: bool) -> Option<(&str, &str, Decimal)> {
    let key = payment_key(row, rounding, row.source_id.starts_with(WORKBOOK_PREFIX))?;
    Some((key.date, key.currency, key.amount))
}

#[derive(PartialEq, Eq, Hash)]
struct PaymentKey<'a> {
    date: &'a str,
    ticker: String,
    currency: &'a str,
    amount: Decimal,
}

fn payment_key(row: &DividendInput, rounding: bool, is_workbook: bool) -> Option<PaymentKey<'_>> {
    let mut amount = Decimal::from_str_exact(&row.amount).ok()?;
    let currency = if row.currency == "GBX" {
        // Moving the decimal point is exact. An amount whose scale is too high stays for review.
        amount = Decimal::try_from_i128_with_scale(amount.mantissa(), amount.scale() + 2).ok()?;
        "GBP"
    } else {
        &row.currency
    };
    if rounding {
        if !matches!(currency, "CZK" | "EUR" | "GBP" | "USD")
            || (is_workbook && amount.normalize().scale() > 2)
        {
            return None;
        }
        amount = amount.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
        if amount.is_zero() {
            return None;
        }
    }
    Some(PaymentKey {
        date: &row.date,
        ticker: symbol(&row.ticker),
        currency,
        amount,
    })
}

fn automatic_matches<'a>(
    incoming: impl Iterator<Item = &'a DividendInput>,
    saved: impl Iterator<Item = &'a DividendInput>,
    rounding: bool,
) -> Vec<(String, String)> {
    let mut groups: HashMap<_, Vec<&DividendInput>> = HashMap::new();
    for row in incoming {
        if let Some(key) = payment_key(row, rounding, false) {
            groups.entry(key).or_default().push(row);
        }
    }
    let mut recorded: HashMap<_, Vec<&DividendInput>> = HashMap::new();
    for row in saved {
        if rounding && !row.source_id.starts_with(WORKBOOK_PREFIX) {
            continue;
        }
        if let Some(key) = payment_key(row, rounding, true) {
            recorded.entry(key).or_default().push(row);
        }
    }
    let mut result = Vec::new();
    for (key, rows) in groups {
        let Some(saved) = recorded.remove(&key) else {
            continue;
        };
        let first = rows[0];
        // Do not guess which listing or which distinct gross amount a rounded workbook row represents.
        if rows.iter().any(|row| {
            !row.ticker.eq_ignore_ascii_case(&first.ticker)
                || (rounding && row.amount != first.amount)
        }) {
            continue;
        }
        let eligible = saved.into_iter().filter(|old| {
            old.ticker.eq_ignore_ascii_case(&first.ticker)
                || old.ticker.eq_ignore_ascii_case(&key.ticker)
        });
        result.extend(
            rows.into_iter()
                .zip(eligible)
                .map(|(row, old)| (row.source_id.clone(), old.source_id.clone())),
        );
    }
    result
}

fn symbol(ticker: &str) -> String {
    // Trading 212 uses exchange-qualified tickers such as AAPL_US_EQ.
    let ticker = ticker.to_ascii_uppercase();
    if let Some((symbol, market)) = ticker
        .strip_suffix("_EQ")
        .and_then(|ticker| ticker.rsplit_once('_'))
    {
        if market.len() == 2 && market.bytes().all(|byte| byte.is_ascii_uppercase()) {
            return symbol.to_owned();
        }
    }
    ticker
}

fn review_symbol(ticker: &str) -> String {
    // Less common identifiers use a lowercase listing marker, such as a final `l`.
    // These aliases help find review candidates and never trigger automatic matches.
    if let Some(base) = ticker.strip_suffix("_EQ") {
        if base.as_bytes().last().is_some_and(u8::is_ascii_lowercase) {
            return base[..base.len() - 1].to_ascii_uppercase();
        }
    }
    symbol(ticker)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, ticker: &str, amount: &str, currency: &str) -> DividendInput {
        DividendInput {
            account_id: "8".into(),
            source_id: id.into(),
            date: "2026-03-20".into(),
            ticker: ticker.into(),
            amount: amount.into(),
            currency: currency.into(),
            tax: None,
            tax_currency: None,
        }
    }

    #[test]
    fn consumes_only_one_legacy_row_for_two_identical_broker_payments() {
        let legacy = row("investment-ods:dividend-data:row:1", "SYNA", "1.23", "USD");
        let first = row("trading212:a", "SYNA_US_EQ", "1.234", "USD");
        let second = row("trading212:b", "SYNA_US_EQ", "1.234", "USD");
        let broker = vec![second.clone(), first.clone()];
        let initial = compare(&broker, vec![legacy.clone()], &[])
            .unwrap_or_else(|error| panic!("{}", error.message));
        assert_eq!(initial.matches.len(), 1);
        assert_eq!(initial.matches[0].source_id, first.source_id);
        assert_eq!(initial.pending.len(), 1);
        assert!(initial.pending.contains_key(&second.source_id));
        assert!(initial.possible.is_empty());

        let replay = compare(&broker, vec![legacy, second], &initial.matches)
            .unwrap_or_else(|error| panic!("{}", error.message));
        assert_eq!(replay.already_recorded, 2);
        assert!(
            replay.matches.is_empty() && replay.pending.is_empty() && replay.possible.is_empty()
        );
    }

    #[test]
    fn exact_subunit_conversion_keeps_ambiguous_listings_for_review() {
        let workbook = row("investment-ods:dividend-data:row:1", "SYN", "1.23", "GBP");
        let first = row("trading212:a", "SYN_GB_EQ", "123", "GBX");
        let alternate = row("trading212:b", "SYN_CA_EQ", "1.23", "GBP");
        let initial = compare(&[first.clone()], vec![workbook.clone()], &[])
            .unwrap_or_else(|error| panic!("{}", error.message));
        assert_eq!(initial.matches.len(), 1);
        let ambiguous = compare(&[first, alternate], vec![workbook], &[])
            .unwrap_or_else(|error| panic!("{}", error.message));
        assert_eq!(ambiguous.possible.len(), 2);
        assert!(ambiguous.matches.is_empty() && ambiguous.pending.is_empty());
    }
}
