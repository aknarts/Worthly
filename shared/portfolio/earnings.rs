use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::Currency;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EarningsAmounts {
    #[serde(with = "exact_decimal")]
    pub gross_pay: Option<Decimal>,
    #[serde(with = "exact_decimal")]
    pub net_pay: Option<Decimal>,
    #[serde(with = "exact_decimal")]
    pub payable: Option<Decimal>,
    #[serde(with = "exact_decimal")]
    pub bank_transfer: Option<Decimal>,
    #[serde(with = "exact_decimal")]
    pub espp_deduction: Option<Decimal>,
    #[serde(with = "exact_decimal")]
    pub espp_refund: Option<Decimal>,
    #[serde(with = "exact_decimal")]
    pub espp_purchase_spend: Option<Decimal>,
    #[serde(with = "exact_decimal")]
    pub espp_benefit: Option<Decimal>,
    #[serde(with = "exact_decimal")]
    pub employee_pension: Option<Decimal>,
    #[serde(with = "exact_decimal")]
    pub employer_pension: Option<Decimal>,
    #[serde(with = "exact_decimal")]
    pub investments: Option<Decimal>,
    #[serde(with = "exact_decimal")]
    pub mortgage_principal: Option<Decimal>,
    #[serde(with = "exact_decimal")]
    pub bonus: Option<Decimal>,
    #[serde(with = "exact_decimal")]
    pub other_employer_benefits: Option<Decimal>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EarningsEntry {
    pub period: NaiveDate,
    pub currency: Currency,
    pub paid_on: Option<NaiveDate>,
    pub amounts: EarningsAmounts,
    #[serde(default)]
    pub principal_estimated: bool,
}

impl EarningsEntry {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.period.day() != 1
            || !(1900..=9999).contains(&self.period.year())
            || self
                .paid_on
                .is_some_and(|date| !(1900..=9999).contains(&date.year()))
        {
            return Err("Supply a valid payroll month and payment date.");
        }
        let a = &self.amounts;
        if a == &EarningsAmounts::default() {
            return Err("Enter at least one amount.");
        }
        let nonnegative = [
            a.espp_deduction,
            a.espp_refund,
            a.espp_purchase_spend,
            a.espp_benefit,
            a.employee_pension,
            a.employer_pension,
            a.investments,
            a.mortgage_principal,
            a.other_employer_benefits,
        ];
        if nonnegative
            .into_iter()
            .flatten()
            .any(|value| value < Decimal::ZERO)
        {
            return Err("Enter contributions, refunds, and benefits as positive amounts or zero.");
        }
        if nonnegative
            .into_iter()
            .chain([a.gross_pay, a.net_pay, a.payable, a.bank_transfer, a.bonus])
            .flatten()
            .any(|value| value.abs() > Decimal::from(1_000_000_000_000_000_i64))
        {
            return Err("An amount exceeds the supported range.");
        }
        if self.principal_estimated && a.mortgage_principal.is_none() {
            return Err("Enter a mortgage principal amount to mark it estimated.");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EarningsRecord {
    pub id: String,
    pub revision: String,
    pub entry: EarningsEntry,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContractorAssumptions {
    pub weekdays: u16,
    pub holidays: u16,
    pub time_off: u16,
    #[serde(default, with = "exact_decimal")]
    pub espp_discount_percent: Option<Decimal>,
}

impl ContractorAssumptions {
    pub fn billable_days(&self) -> Option<u16> {
        self.weekdays
            .checked_sub(self.holidays)?
            .checked_sub(self.time_off)
            .filter(|days| *days > 0)
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.weekdays > 366 || self.billable_days().is_none() {
            return Err("Enter a weekday baseline with at least one billable day after holidays and time off.");
        }
        if self.espp_discount_percent.is_some_and(|value| {
            value < Decimal::ZERO || value > Decimal::from(99) || value.scale() > 6
        }) {
            return Err(
                "Enter an ESPP discount from 0 to 99 percent, with up to six decimal places.",
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContractorSettings {
    pub revision: String,
    pub assumptions: ContractorAssumptions,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EarningsData {
    pub records: Vec<EarningsRecord>,
    pub contractor: Option<ContractorSettings>,
}

mod exact_decimal {
    use rust_decimal::Decimal;
    use serde::{de::Error, Deserialize, Deserializer};

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<Decimal>, D::Error> {
        Option::<String>::deserialize(deserializer)?
            .map(|value| {
                Decimal::from_str_exact(&value)
                    .map_err(|_| D::Error::custom("expected an exact decimal string"))
            })
            .transpose()
    }

    pub use rust_decimal::serde::str_option::serialize;
}
