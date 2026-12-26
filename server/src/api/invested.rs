use std::collections::{HashMap, VecDeque};

use chrono::NaiveDate;
use rust_decimal::Decimal;
use sqlx::{MySql, Transaction};

use crate::{portfolio::InvestedFromCashFlows, snapshots::Currency};

pub(super) type InvestedAmounts = HashMap<(NaiveDate, u64, Currency), InvestedFromCashFlows>;

#[derive(sqlx::FromRow)]
struct SavedInvested {
    snapshot_date: NaiveDate,
    account_id: u64,
    #[sqlx(try_from = "String")]
    currency: Currency,
    invested_amount: Option<Decimal>,
}

#[derive(sqlx::FromRow)]
struct Funding {
    account_id: u64,
    #[sqlx(try_from = "String")]
    currency: Currency,
    effective_on: NaiveDate,
    boundary_known: bool,
    amount: Decimal,
}

pub(super) async fn load(
    tx: &mut Transaction<'_, MySql>,
    portfolio_id: u64,
    through: Option<NaiveDate>,
) -> Result<InvestedAmounts, sqlx::Error> {
    let Some(through) = through else {
        return Ok(HashMap::new());
    };
    let saved: Vec<SavedInvested> = sqlx::query_as(
        "SELECT s.snapshot_date, v.account_id, v.currency, v.invested_amount
         FROM snapshots s
         JOIN valuations v ON v.portfolio_id = s.portfolio_id AND v.snapshot_id = s.id
         WHERE s.portfolio_id = ? AND s.snapshot_date <= ?
         ORDER BY s.snapshot_date",
    )
    .bind(portfolio_id)
    .bind(through)
    .fetch_all(&mut **tx)
    .await?;
    let Some(first) = saved.first() else {
        return Ok(HashMap::new());
    };
    let flows = sqlx::query_as(
        "SELECT account_id, currency, effective_on, boundary_known, amount
         FROM cash_flows
         WHERE portfolio_id = ? AND effective_on >= ? AND effective_on <= ?
         ORDER BY effective_on, source_id",
    )
    .bind(portfolio_id)
    .bind(first.snapshot_date)
    .bind(through)
    .fetch_all(&mut **tx)
    .await?;
    Ok(project(saved, flows))
}

fn project(saved: Vec<SavedInvested>, flows: Vec<Funding>) -> InvestedAmounts {
    let mut accounts = HashMap::<_, RollForward>::new();
    for flow in flows {
        accounts
            .entry((flow.account_id, flow.currency))
            .or_default()
            .flows
            .push_back(flow);
    }

    let mut results = HashMap::new();
    for valuation in saved {
        if let Some(account) = accounts.get_mut(&(valuation.account_id, valuation.currency)) {
            if let Some(amount) = account.at_snapshot(&valuation) {
                results.insert(
                    (
                        valuation.snapshot_date,
                        valuation.account_id,
                        valuation.currency,
                    ),
                    amount,
                );
            }
        }
    }
    results
}

#[derive(Default)]
struct RollForward {
    flows: VecDeque<Funding>,
    last_saved: Option<Decimal>,
    invested: Option<Decimal>,
    tracked: bool,
    funding_since_anchor: bool,
    uncertain_at_anchor: bool,
}

impl RollForward {
    fn at_snapshot(&mut self, valuation: &SavedInvested) -> Option<InvestedFromCashFlows> {
        let date = valuation.snapshot_date;
        let mut uncertain_today = false;
        while let Some(flow) = self.flows.pop_front_if(|flow| flow.effective_on <= date) {
            uncertain_today |= !flow.boundary_known && flow.effective_on == date;
            self.invested = self
                .invested
                .and_then(|total| total.checked_add(flow.amount));
            self.tracked = true;
            self.funding_since_anchor = true;
        }

        // A changed saved amount already describes funding through its snapshot date.
        // Repeated amounts in historical snapshots are carried forward from the prior anchor.
        if let Some(amount) = valuation
            .invested_amount
            .filter(|amount| Some(*amount) != self.last_saved)
        {
            self.last_saved = Some(amount);
            self.invested = Some(amount);
            self.funding_since_anchor = false;
            self.uncertain_at_anchor = uncertain_today;
            return None;
        }

        (self.last_saved.is_some()
            && (self.funding_since_anchor
                || self.uncertain_at_anchor
                || (self.tracked && valuation.invested_amount.is_none())))
        .then(|| InvestedFromCashFlows {
            amount: self
                .invested
                .filter(|_| !self.uncertain_at_anchor && !uncertain_today)
                .map(|amount| amount.normalize()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2024, 1, day).unwrap()
    }

    fn saved(day: u32, amount: Option<i64>) -> SavedInvested {
        SavedInvested {
            snapshot_date: date(day),
            account_id: 1,
            currency: Currency::Czk,
            invested_amount: amount.map(Decimal::from),
        }
    }

    fn flow(day: u32, amount: i64, boundary_known: bool) -> Funding {
        Funding {
            account_id: 1,
            currency: Currency::Czk,
            effective_on: date(day),
            boundary_known,
            amount: Decimal::from(amount),
        }
    }

    #[test]
    fn applies_signed_flows_to_repeated_or_blank_amounts_and_respects_new_anchors() {
        let history = vec![
            saved(1, Some(100)),
            saved(2, Some(100)),
            saved(3, None),
            saved(4, Some(140)),
            saved(5, None),
            saved(6, None),
        ];
        let amounts = project(
            history,
            vec![
                flow(1, 50, true),
                flow(2, 30, true),
                flow(3, -8, true),
                flow(4, 4, true),
                flow(6, -15, true),
            ],
        );
        assert_eq!(
            amounts.len(),
            4,
            "The saved anchors already include their same-day funding."
        );
        for (day, amount) in [(2, 130), (3, 122), (5, 140), (6, 125)] {
            assert_eq!(
                amounts[&(date(day), 1, Currency::Czk)].amount,
                Some(Decimal::from(amount))
            );
        }
    }

    #[test]
    fn unknown_timing_hides_only_affected_projections() {
        let history = vec![
            saved(1, Some(100)),
            saved(2, Some(100)),
            saved(3, Some(100)),
            saved(4, Some(160)),
            saved(5, Some(160)),
            saved(6, Some(180)),
            saved(7, Some(180)),
        ];
        let amounts = project(
            history,
            vec![flow(2, 20, false), flow(4, 15, false), flow(7, 5, true)],
        );
        assert_eq!(amounts[&(date(2), 1, Currency::Czk)].amount, None);
        assert_eq!(
            amounts[&(date(3), 1, Currency::Czk)].amount,
            Some(Decimal::from(120))
        );
        assert!(!amounts.contains_key(&(date(4), 1, Currency::Czk)));
        assert_eq!(amounts[&(date(5), 1, Currency::Czk)].amount, None);
        assert_eq!(
            amounts[&(date(7), 1, Currency::Czk)].amount,
            Some(Decimal::from(185))
        );
    }

    #[test]
    fn requires_a_baseline_for_each_account_and_native_currency() {
        let history = vec![
            saved(1, None),
            SavedInvested {
                currency: Currency::Usd,
                ..saved(1, Some(100))
            },
            SavedInvested {
                account_id: 2,
                ..saved(1, Some(100))
            },
            saved(2, None),
            SavedInvested {
                currency: Currency::Usd,
                ..saved(2, Some(100))
            },
            SavedInvested {
                account_id: 2,
                ..saved(2, Some(100))
            },
        ];
        assert!(project(history, vec![flow(2, 30, true)]).is_empty());
    }
}
