use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::Deserialize;
use std::collections::BTreeMap;

use super::{exchange::rate_between, Currency, PlatformEntry, PortfolioSnapshot};

#[derive(Deserialize)]
pub struct CashFlow {
    pub source_id: String,
    pub date: NaiveDate,
    pub uncertain_boundary: bool,
    pub platform: String,
    pub currency: Currency,
    pub amount: Decimal,
}

#[derive(Deserialize)]
pub struct CashFlowPeriod {
    pub cash_flows: Vec<CashFlow>,
    pub tracked_platforms: Vec<String>,
}

pub struct PlatformComparison<'a> {
    pub platform: &'a str,
    pub opening: Option<Decimal>,
    pub closing: Option<Decimal>,
    pub change: Option<Decimal>,
    pub change_percent: Option<Decimal>,
    pub fx: Option<Decimal>,
    pub cash_flow: Option<Decimal>,
    pub adjusted: Option<Decimal>,
    pub adjusted_percent: Option<Decimal>,
    pub coverage: &'static str,
}

pub fn compare_platforms<'a>(
    opening: &'a PortfolioSnapshot,
    closing: &'a PortfolioSnapshot,
    period: Option<&'a CashFlowPeriod>,
    currency: Currency,
) -> Vec<PlatformComparison<'a>> {
    let mut platforms: BTreeMap<&str, PlatformPeriod<'_>> = BTreeMap::new();
    for entry in &opening.entries {
        platforms
            .entry(&entry.platform)
            .or_default()
            .opening
            .push(entry);
    }
    for entry in &closing.entries {
        platforms
            .entry(&entry.platform)
            .or_default()
            .closing
            .push(entry);
    }
    if let Some(period) = period {
        for flow in &period.cash_flows {
            platforms
                .entry(&flow.platform)
                .or_default()
                .flows
                .push(flow);
        }
        for platform in &period.tracked_platforms {
            if let Some(data) = platforms.get_mut(platform.as_str()) {
                data.has_flows = true;
            }
        }
    }
    platforms
        .into_iter()
        .map(|(platform, data)| data.compare(platform, opening, closing, currency))
        .collect()
}

#[derive(Default)]
struct PlatformPeriod<'a> {
    opening: Vec<&'a PlatformEntry>,
    closing: Vec<&'a PlatformEntry>,
    flows: Vec<&'a CashFlow>,
    has_flows: bool,
}

impl PlatformPeriod<'_> {
    fn compare<'a>(
        &self,
        platform: &'a str,
        opening: &PortfolioSnapshot,
        closing: &PortfolioSnapshot,
        currency: Currency,
    ) -> PlatformComparison<'a> {
        let opening_value = balance(&self.opening, opening, currency);
        let closing_value = balance(&self.closing, closing, currency);
        let change = closing_value
            .zip(opening_value)
            .and_then(|(closing, opening)| closing.checked_sub(opening));
        let uncertain_boundary = self.flows.iter().any(|flow| flow.uncertain_boundary);
        let cash_flow = (self.has_flows && !uncertain_boundary)
            .then(|| self.cash_flows_in_currency(closing, currency))
            .flatten();
        let same_currencies = !self.opening.is_empty()
            && Currency::all().into_iter().all(|currency| {
                has_currency(&self.opening, currency) == has_currency(&self.closing, currency)
            });
        let coverage = match (self.opening.is_empty(), self.closing.is_empty()) {
            (true, true) => "Cash flows only",
            (true, false) => "Appears in closing snapshot",
            (false, true) => "Appears in opening snapshot",
            (false, false) if !same_currencies => "Currencies changed",
            (false, false) if change.is_none() => "Value or exchange rate missing",
            _ => "",
        };
        let fx = same_currencies
            .then(|| self.fx_change(opening, closing, currency))
            .flatten();
        let reconciled =
            self.has_flows && same_currencies && !uncertain_boundary && self.reconciles();
        let adjusted = if reconciled {
            change
                .zip(fx)
                .zip(cash_flow)
                .and_then(|((change, fx), cash)| change.checked_sub(fx)?.checked_sub(cash))
        } else {
            None
        };
        PlatformComparison {
            platform,
            opening: opening_value.filter(|_| !self.opening.is_empty()),
            closing: closing_value.filter(|_| !self.closing.is_empty()),
            change: change.filter(|_| !self.opening.is_empty() || !self.closing.is_empty()),
            change_percent: percent_change(change.filter(|_| same_currencies), opening_value),
            fx,
            cash_flow,
            adjusted,
            adjusted_percent: percent_change(adjusted, opening_value),
            coverage: if coverage.is_empty() && uncertain_boundary {
                "Cash flow timing is unclear at a snapshot date"
            } else if coverage.is_empty() && self.has_flows && !reconciled {
                "Invested amounts differ from cash flows or are missing"
            } else {
                coverage
            },
        }
    }

    fn fx_change(
        &self,
        opening: &PortfolioSnapshot,
        closing: &PortfolioSnapshot,
        currency: Currency,
    ) -> Option<Decimal> {
        self.opening.iter().try_fold(Decimal::ZERO, |total, entry| {
            let opening_rate = rate_between(&opening.exchange_rates, entry.currency, currency)?;
            let closing_rate = rate_between(&closing.exchange_rates, entry.currency, currency)?;
            let rate_change = closing_rate.checked_sub(opening_rate)?;
            total.checked_add(entry.current_value_amount?.checked_mul(rate_change)?)
        })
    }

    fn cash_flows_in_currency(
        &self,
        closing: &PortfolioSnapshot,
        currency: Currency,
    ) -> Option<Decimal> {
        self.flows.iter().try_fold(Decimal::ZERO, |total, flow| {
            let rate = rate_between(&closing.exchange_rates, flow.currency, currency)?;
            total.checked_add(flow.amount.checked_mul(rate)?)
        })
    }

    fn reconciles(&self) -> bool {
        Currency::all().into_iter().all(|currency| {
            if !has_currency(&self.opening, currency) {
                return !self.flows.iter().any(|flow| flow.currency == currency);
            }
            let invested = |entries: &[&PlatformEntry]| {
                entries
                    .iter()
                    .filter(|entry| entry.currency == currency)
                    .try_fold(Decimal::ZERO, |total, entry| {
                        total.checked_add(entry.effective_invested_amount()?)
                    })
            };
            let net_flows = self
                .flows
                .iter()
                .filter(|flow| flow.currency == currency)
                .try_fold(Decimal::ZERO, |total, flow| total.checked_add(flow.amount));
            invested(&self.closing)
                .zip(invested(&self.opening))
                .zip(net_flows)
                .and_then(|((end, start), flows)| end.checked_sub(start)?.checked_sub(flows))
                .is_some_and(|difference| difference.round_dp(2).is_zero())
        })
    }
}

fn has_currency(entries: &[&PlatformEntry], currency: Currency) -> bool {
    entries.iter().any(|entry| entry.currency == currency)
}

fn balance(
    entries: &[&PlatformEntry],
    snapshot: &PortfolioSnapshot,
    currency: Currency,
) -> Option<Decimal> {
    entries.iter().try_fold(Decimal::ZERO, |total, entry| {
        total.checked_add(entry.current_value_in_currency(currency, &snapshot.exchange_rates)?)
    })
}

pub fn percent_change(change: Option<Decimal>, opening: Option<Decimal>) -> Option<Decimal> {
    let opening = opening.filter(|amount| *amount > Decimal::ZERO)?;
    change?
        .checked_div(opening)?
        .checked_mul(Decimal::ONE_HUNDRED)
}

#[cfg(test)]
mod tests {
    use super::super::ExchangeRate;
    use super::*;

    fn snapshot(day: u32, balance: i32, invested: i32, fx: i32) -> PortfolioSnapshot {
        let date = NaiveDate::from_ymd_opt(2024, 1, day).unwrap();
        PortfolioSnapshot::new(
            date,
            vec![PlatformEntry::new(
                "Synthetic",
                Decimal::from(invested),
                Decimal::from(balance),
                Currency::USD,
            )],
        )
        .with_exchange_rates(vec![ExchangeRate::new(
            date,
            Currency::USD,
            Currency::CZK,
            Decimal::from(fx),
        )])
    }

    fn recorded_flows(date: NaiveDate) -> CashFlowPeriod {
        let flows = [("deposit", 25), ("withdrawal", -5)];
        CashFlowPeriod {
            tracked_platforms: vec!["Synthetic".into()],
            cash_flows: flows
                .into_iter()
                .map(|(source_id, amount)| CashFlow {
                    source_id: source_id.into(),
                    date,
                    uncertain_boundary: false,
                    platform: "Synthetic".into(),
                    currency: Currency::USD,
                    amount: Decimal::from(amount),
                })
                .collect(),
        }
    }

    #[test]
    fn balance_change_reconciles_to_fx_cash_flows_and_adjusted_change() {
        let opening = snapshot(1, 100, 80, 20);
        let closing = snapshot(31, 125, 100, 25);
        let period = recorded_flows(opening.date);
        let rows = compare_platforms(&opening, &closing, Some(&period), Currency::CZK);
        let row = &rows[0];
        assert_eq!(row.change, Some(Decimal::from(1125)));
        assert_eq!(row.fx, Some(Decimal::from(500)));
        assert_eq!(row.cash_flow, Some(Decimal::from(500)));
        assert_eq!(row.adjusted, Some(Decimal::from(125)));
        assert_eq!(row.adjusted_percent, Some(Decimal::new(625, 2)));

        let rows = compare_platforms(&opening, &closing, Some(&period), Currency::USD);
        let row = &rows[0];
        assert_eq!(row.change, Some(Decimal::from(25)));
        assert_eq!(row.fx, Some(Decimal::ZERO));
        assert_eq!(row.cash_flow, Some(Decimal::from(20)));
        assert_eq!(row.adjusted, Some(Decimal::from(5)));
        assert_eq!(row.adjusted_percent, Some(Decimal::from(5)));
    }

    #[test]
    fn mismatches_and_missing_rates_never_look_like_performance() {
        let opening = snapshot(1, 100, 80, 20);
        let mut closing = snapshot(31, 125, 105, 25);
        let period = recorded_flows(opening.date);
        let rows = compare_platforms(&opening, &closing, Some(&period), Currency::CZK);
        assert_eq!(rows[0].cash_flow, Some(Decimal::from(500)));
        assert!(rows[0].adjusted.is_none());
        closing.exchange_rates.clear();
        let rows = compare_platforms(&opening, &closing, Some(&period), Currency::CZK);
        assert!(rows[0].change.is_none());
        assert!(rows[0].fx.is_none());
        assert!(rows[0].cash_flow.is_none());
    }

    #[test]
    fn added_platform_has_contribution_without_a_comparable_percentage() {
        let mut opening = snapshot(1, 100, 80, 20);
        opening.entries.clear();
        let closing = snapshot(31, 125, 100, 25);
        let rows = compare_platforms(&opening, &closing, None, Currency::CZK);
        assert_eq!(rows[0].change, Some(Decimal::from(3125)));
        assert!(rows[0].opening.is_none());
        assert!(rows[0].change_percent.is_none());
        assert!(rows[0].fx.is_none());
    }
}
