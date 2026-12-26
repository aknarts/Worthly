use std::collections::{BTreeMap, HashMap};

use rust_decimal::Decimal;
use sqlx::{MySql, Transaction};

use super::{cash_flows, invalid, invested, parse_date, ApiError};
use crate::{
    analytics::{
        Allocation, LatestPortfolio, NetWorthPoint, PlatformMovement, PortfolioOverview,
        SnapshotComparison,
    },
    cash_flows::CashFlowRange,
    portfolio::{
        compare_platforms, percent_change, CashFlow, CashFlowPeriod, Currency, ExchangeRate,
        PlatformEntry, PortfolioSnapshot,
    },
    snapshots::{self, SnapshotData, SnapshotError},
};

const CURRENCY: Currency = Currency::CZK;

pub(super) async fn overview(
    tx: &mut Transaction<'_, MySql>,
    portfolio_id: u64,
) -> Result<PortfolioOverview, ApiError> {
    let names = names(tx, portfolio_id).await?;
    let mut history = Vec::new();
    let mut latest = None;
    let snapshots = snapshots::list(tx, portfolio_id).await?;
    let invested = invested::load(
        tx,
        portfolio_id,
        snapshots.first().map(|(_, data)| data.date),
    )
    .await?;
    for (_, data) in snapshots {
        let snapshot = as_snapshot(data, &names, &invested)?;
        let value = snapshot.total_value_in_currency(CURRENCY);
        if latest.is_none() {
            latest = Some(LatestPortfolio {
                date: snapshot.date.to_string(),
                value: exact(value),
                invested: exact(snapshot.total_invested_in_currency(CURRENCY)),
                gain_loss: exact(snapshot.total_profit_loss_in_currency(CURRENCY)),
                gain_loss_percent: exact(snapshot.total_profit_loss_percent(CURRENCY)),
                allocation: allocation(&snapshot),
            });
        }
        history.push(NetWorthPoint {
            date: snapshot.date.to_string(),
            value: exact(value),
        });
    }
    history.reverse();
    Ok(PortfolioOverview {
        currency: CURRENCY.code().into(),
        history,
        latest,
    })
}

pub(super) async fn compare(
    tx: &mut Transaction<'_, MySql>,
    portfolio_id: u64,
    range: CashFlowRange,
) -> Result<SnapshotComparison, ApiError> {
    let from = parse_date(&range.from)?;
    let through = parse_date(&range.through)?;
    if from >= through {
        return Err(invalid("The opening date must precede the closing date."));
    }
    let names = names(tx, portfolio_id).await?;
    let rows: Vec<(u64, chrono::NaiveDate)> = sqlx::query_as(
        "SELECT id, snapshot_date FROM snapshots WHERE portfolio_id = ? AND snapshot_date IN (?, ?)
         ORDER BY snapshot_date",
    )
    .bind(portfolio_id)
    .bind(from)
    .bind(through)
    .fetch_all(&mut **tx)
    .await?;
    let [(opening_id, opening_date), (closing_id, closing_date)] = rows.as_slice() else {
        return Err(SnapshotError::NotFound.into());
    };
    let invested = invested::load(tx, portfolio_id, Some(through)).await?;
    let opening = as_snapshot(
        snapshots::read_details(tx, *opening_id, *opening_date).await?,
        &names,
        &invested,
    )?;
    let closing = as_snapshot(
        snapshots::read_details(tx, *closing_id, *closing_date).await?,
        &names,
        &invested,
    )?;
    let period = cash_flows::list(tx, portfolio_id, range).await?;
    let period = CashFlowPeriod {
        cash_flows: period
            .cash_flows
            .into_iter()
            .map(|flow| {
                Ok(CashFlow {
                    source_id: flow.source_id,
                    date: parse_date(&flow.date)?,
                    uncertain_boundary: flow.uncertain_boundary,
                    platform: flow.platform,
                    currency: Currency::from_code(&flow.currency),
                    amount: Decimal::from_str_exact(&flow.amount)
                        .map_err(|_| ApiError::internal())?,
                })
            })
            .collect::<Result<_, ApiError>>()?,
        tracked_platforms: period.tracked_platforms,
    };
    let opening_value = opening.total_value_in_currency(CURRENCY);
    let closing_value = closing.total_value_in_currency(CURRENCY);
    let change = closing_value
        .zip(opening_value)
        .and_then(|(end, start)| end.checked_sub(start));
    let mut rows = compare_platforms(&opening, &closing, Some(&period), CURRENCY);
    rows.sort_by(|left, right| {
        right
            .change
            .cmp(&left.change)
            .then_with(|| left.platform.cmp(right.platform))
    });
    let platforms = rows
        .into_iter()
        .map(|row| PlatformMovement {
            platform: row.platform.into(),
            opening: exact(row.opening),
            closing: exact(row.closing),
            contribution: exact(row.change),
            balance_change_percent: exact(row.change_percent),
            fx_effect: exact(row.fx),
            net_cash_flows: exact(row.cash_flow),
            adjusted_change: exact(row.adjusted),
            adjusted_change_percent: exact(row.adjusted_percent),
            coverage: (!row.coverage.is_empty()).then(|| row.coverage.to_owned()),
        })
        .collect();
    Ok(SnapshotComparison {
        currency: CURRENCY.code().into(),
        from: from.to_string(),
        through: through.to_string(),
        opening_value: exact(opening_value),
        closing_value: exact(closing_value),
        value_change: exact(change),
        value_change_percent: exact(percent_change(change, opening_value)),
        platforms,
    })
}

async fn names(
    tx: &mut Transaction<'_, MySql>,
    portfolio_id: u64,
) -> Result<HashMap<u64, String>, ApiError> {
    let accounts: Vec<(u64, String)> =
        sqlx::query_as("SELECT id, name FROM tracked_accounts WHERE portfolio_id = ?")
            .bind(portfolio_id)
            .fetch_all(&mut **tx)
            .await?;
    Ok(accounts.into_iter().collect())
}

fn as_snapshot(
    data: SnapshotData,
    names: &HashMap<u64, String>,
    invested: &invested::InvestedAmounts,
) -> Result<PortfolioSnapshot, ApiError> {
    let entries = data
        .valuations
        .into_iter()
        .map(|value| {
            Ok(PlatformEntry {
                platform: names
                    .get(&value.account_id)
                    .ok_or_else(ApiError::internal)?
                    .clone(),
                currency: Currency::from_code(value.currency.code()),
                invested_amount: value.invested_amount,
                invested_from_cash_flows: invested
                    .get(&(data.date, value.account_id, value.currency))
                    .copied(),
                current_value_amount: value.balance,
            })
        })
        .collect::<Result<_, ApiError>>()?;
    let exchange_rates = data
        .exchange_rates
        .into_iter()
        .map(|rate| ExchangeRate {
            date: rate.rate_date,
            from_currency: Currency::from_code(rate.from_currency.code()),
            to_currency: Currency::from_code(rate.to_currency.code()),
            rate: rate.rate,
        })
        .collect();
    Ok(PortfolioSnapshot {
        date: data.date,
        entries,
        exchange_rates,
    })
}

fn allocation(snapshot: &PortfolioSnapshot) -> Vec<Allocation> {
    let mut totals: BTreeMap<&str, Option<Decimal>> = BTreeMap::new();
    for entry in &snapshot.entries {
        let value = entry.current_value_in_currency(CURRENCY, &snapshot.exchange_rates);
        let total = totals.entry(&entry.platform).or_insert(Some(Decimal::ZERO));
        *total = total
            .zip(value)
            .and_then(|(total, value)| total.checked_add(value));
    }
    let mut totals: Vec<_> = totals.into_iter().collect();
    totals.sort_by(|(left_name, left), (right_name, right)| {
        right.cmp(left).then_with(|| left_name.cmp(right_name))
    });
    totals
        .into_iter()
        .map(|(platform, value)| Allocation {
            platform: platform.into(),
            value: exact(value),
        })
        .collect()
}

fn exact(value: Option<Decimal>) -> Option<String> {
    value.map(|amount| amount.normalize().to_string())
}
