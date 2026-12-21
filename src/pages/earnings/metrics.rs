use chrono::{Months, NaiveDate};
use rust_decimal::Decimal;

use crate::models::{
    earnings::{ContractorAssumptions, EarningsAmounts, EarningsRecord},
    Currency,
};

pub(super) fn months(
    records: &[EarningsRecord],
    currency: Currency,
    year: Option<i32>,
) -> Vec<(NaiveDate, Option<&EarningsRecord>)> {
    let start = if let Some(year) = year {
        NaiveDate::from_ymd_opt(year, 1, 1)
    } else {
        records
            .iter()
            .filter(|record| record.entry.currency == currency)
            .map(|record| record.entry.period)
            .max()
            .and_then(|latest| latest.checked_sub_months(Months::new(11)))
    };
    start
        .into_iter()
        .flat_map(|start| {
            (0..12).filter_map(move |index| start.checked_add_months(Months::new(index)))
        })
        .map(|month| {
            let record = records
                .iter()
                .find(|record| record.entry.period == month && record.entry.currency == currency);
            (month, record)
        })
        .collect()
}

#[derive(Default)]
pub(super) struct Total {
    pub sum: Decimal,
    pub count: usize,
}

impl Total {
    fn add(&mut self, value: Option<Decimal>) {
        if let Some(value) = value {
            self.sum += value;
            self.count += 1;
        }
    }

    pub fn average(&self) -> Option<Decimal> {
        self.value().map(|total| total / Decimal::from(self.count))
    }

    pub fn value(&self) -> Option<Decimal> {
        (self.count > 0).then_some(self.sum)
    }
}

#[derive(Default)]
pub(super) struct Rates {
    monthly: Vec<Decimal>,
}

impl Rates {
    pub fn average(&self) -> Option<Decimal> {
        let count = Decimal::from(self.monthly.len());
        self.monthly
            .iter()
            .try_fold(Decimal::ZERO, |sum, rate| sum.checked_add(*rate))?
            .checked_div(count)
    }

    pub fn median(&self) -> Option<Decimal> {
        let mut values = self.monthly.clone();
        values.sort_unstable();
        let right = values.len() / 2;
        let middle = *values.get(right)?;
        Some(if values.len() % 2 == 0 {
            middle / Decimal::TWO + values[right - 1] / Decimal::TWO
        } else {
            middle
        })
    }

    pub fn count(&self) -> usize {
        self.monthly.len()
    }
}

#[derive(Default)]
pub(super) struct Summary {
    pub months: usize,
    pub gross: Total,
    pub net: Total,
    pub espp: Total,
    pub pension: Total,
    pub savings: Rates,
    pub savings_with_principal: Rates,
    pub uses_estimated_principal: bool,
    pub compensation: Total,
    pub incomplete_benefit_months: usize,
    pub estimated_espp_months: usize,
}

impl Summary {
    pub fn calculate<'a>(
        records: impl IntoIterator<Item = &'a EarningsRecord>,
        assumptions: Option<&ContractorAssumptions>,
    ) -> Self {
        let mut summary = Self::default();
        for record in records {
            summary.months += 1;
            let a = &record.entry.amounts;
            summary.gross.add(a.gross_pay);
            summary.net.add(a.net_pay);
            summary.espp.add(net_espp(a));
            summary.pension.add(total_pension(a));
            if let Some(rate) = savings_rate(a, false) {
                summary.savings.monthly.push(rate);
            }
            if let Some(rate) = savings_rate(a, true) {
                summary.savings_with_principal.monthly.push(rate);
                summary.uses_estimated_principal |= record.entry.principal_estimated;
            }
            if let Some(gross) = a.gross_pay {
                let (benefit, estimated) = espp_benefit(a, assumptions);
                summary.incomplete_benefit_months +=
                    usize::from(a.employer_pension.is_none() || benefit.is_none());
                summary.estimated_espp_months += usize::from(estimated);
                summary.compensation.add(Some(
                    gross
                        + a.employer_pension.unwrap_or_default()
                        + benefit.unwrap_or_default()
                        + a.other_employer_benefits.unwrap_or_default(),
                ));
            }
        }
        summary
    }

    pub fn daily_rate(&self, assumptions: &ContractorAssumptions) -> Option<Decimal> {
        let days = Decimal::from(assumptions.billable_days()?);
        Some(self.compensation.average()? * Decimal::from(12) / days)
    }
}

pub(super) fn net_espp(a: &EarningsAmounts) -> Option<Decimal> {
    Some(a.espp_deduction? - a.espp_refund?)
}

pub(super) fn total_pension(a: &EarningsAmounts) -> Option<Decimal> {
    Some(a.employee_pension? + a.employer_pension?)
}

pub(super) fn savings_rate(a: &EarningsAmounts, with_principal: bool) -> Option<Decimal> {
    let net = a.net_pay.filter(|value| *value > Decimal::ZERO)?;
    let mut savings = net_espp(a)? + total_pension(a)? + a.investments?;
    if with_principal {
        savings += a.mortgage_principal?;
    }
    savings.checked_div(net)
}

pub(super) fn espp_benefit(
    a: &EarningsAmounts,
    assumptions: Option<&ContractorAssumptions>,
) -> (Option<Decimal>, bool) {
    match (a.espp_benefit, a.espp_purchase_spend) {
        (Some(actual), _) => (Some(actual), false),
        (_, Some(spend)) if spend.is_zero() => (Some(Decimal::ZERO), false),
        (_, Some(spend)) => {
            let estimate = assumptions
                .and_then(|settings| settings.espp_discount_percent)
                .map(|discount| spend * discount / (Decimal::ONE_HUNDRED - discount));
            (estimate, estimate.is_some())
        }
        _ => (None, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::earnings::EarningsEntry;

    fn record(period: &str, currency: Currency, amounts: EarningsAmounts) -> EarningsRecord {
        EarningsRecord {
            id: "1".into(),
            revision: "1".into(),
            entry: EarningsEntry {
                period: NaiveDate::parse_from_str(period, "%Y-%m-%d").unwrap(),
                currency,
                paid_on: None,
                principal_estimated: amounts.mortgage_principal.is_some(),
                amounts,
            },
        }
    }

    #[test]
    fn rate_uses_gross_employer_match_discount_value_and_billable_days() {
        let settings = ContractorAssumptions {
            weekdays: 260,
            holidays: 10,
            time_off: 10,
            espp_discount_percent: Some(Decimal::from(15)),
        };
        let january = record(
            "2025-01-01",
            Currency::CZK,
            EarningsAmounts {
                gross_pay: Some(Decimal::from(1000)),
                net_pay: Some(Decimal::from(800)),
                espp_deduction: Some(Decimal::from(85)),
                espp_refund: Some(Decimal::ZERO),
                espp_purchase_spend: Some(Decimal::from(85)),
                employee_pension: Some(Decimal::from(10)),
                employer_pension: Some(Decimal::from(20)),
                investments: Some(Decimal::from(30)),
                mortgage_principal: Some(Decimal::from(40)),
                other_employer_benefits: Some(Decimal::from(5)),
                ..EarningsAmounts::default()
            },
        );
        let summary = Summary::calculate([&january], Some(&settings));
        assert_eq!(summary.savings.average(), Some(Decimal::new(18125, 5)));
        assert_eq!(
            summary.savings_with_principal.median(),
            Some(Decimal::new(23125, 5))
        );
        assert!(summary.uses_estimated_principal);
        assert_eq!(summary.daily_rate(&settings), Some(Decimal::from(52)));
        assert_eq!(summary.estimated_espp_months, 1);
        assert_eq!(summary.incomplete_benefit_months, 0);

        let mut actual = january;
        actual.entry.amounts.espp_benefit = Some(Decimal::ZERO);
        assert_eq!(
            espp_benefit(&actual.entry.amounts, Some(&settings)),
            (Some(Decimal::ZERO), false)
        );
    }

    #[test]
    fn calendar_window_keeps_gaps_zeroes_and_other_currencies_distinct() {
        let records = [
            record(
                "2024-12-01",
                Currency::CZK,
                EarningsAmounts {
                    net_pay: Some(Decimal::from(600)),
                    ..EarningsAmounts::default()
                },
            ),
            record(
                "2025-02-01",
                Currency::CZK,
                EarningsAmounts {
                    gross_pay: Some(Decimal::from(100)),
                    net_pay: Some(Decimal::ZERO),
                    ..EarningsAmounts::default()
                },
            ),
            record(
                "2025-06-01",
                Currency::EUR,
                EarningsAmounts {
                    net_pay: Some(Decimal::from(90)),
                    ..EarningsAmounts::default()
                },
            ),
        ];
        let window = months(&records, Currency::CZK, None);
        assert_eq!(window.len(), 12);
        assert_eq!(window[11].0, records[1].entry.period);
        assert!(window[10].1.is_none());
        let summary = Summary::calculate(window.iter().filter_map(|(_, record)| *record), None);
        assert_eq!(summary.months, 2);
        assert_eq!(summary.net.average(), Some(Decimal::from(300)));
        assert_eq!(summary.savings.average(), None);
        assert_eq!(summary.incomplete_benefit_months, 1);
        let annual = months(&records, Currency::CZK, Some(2025));
        assert_eq!(annual.iter().filter(|(_, row)| row.is_some()).count(), 1);
    }
}
