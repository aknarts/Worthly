use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Monthly income and savings record
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IncomeRecord {
    pub date: NaiveDate,
    pub salary: Decimal,
    pub espp_contribution: Decimal,
    pub pension_contribution: Decimal,
    pub investment_amount: Decimal,
    pub mortgage_payment: Decimal,
    pub saving_rate: Decimal,
    pub saving_rate_with_mortgage: Decimal,
}

impl IncomeRecord {
    /// Create a new income record
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        date: NaiveDate,
        salary: Decimal,
        espp_contribution: Decimal,
        pension_contribution: Decimal,
        investment_amount: Decimal,
        mortgage_payment: Decimal,
    ) -> Self {
        // Calculate saving rates
        let total_savings = espp_contribution + pension_contribution + investment_amount;
        let saving_rate = if salary > Decimal::ZERO {
            total_savings / salary
        } else {
            Decimal::ZERO
        };
        let saving_rate_with_mortgage = if salary > Decimal::ZERO {
            (total_savings + mortgage_payment) / salary
        } else {
            Decimal::ZERO
        };

        Self {
            date,
            salary,
            espp_contribution,
            pension_contribution,
            investment_amount,
            mortgage_payment,
            saving_rate,
            saving_rate_with_mortgage,
        }
    }

    /// Get total savings amount (excluding mortgage)
    pub fn total_savings(&self) -> Decimal {
        self.espp_contribution + self.pension_contribution + self.investment_amount
    }

    /// Get total savings including mortgage
    pub fn total_savings_with_mortgage(&self) -> Decimal {
        self.total_savings() + self.mortgage_payment
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_income_record_new() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 14).unwrap();
        let salary = Decimal::from_str("75453.00").unwrap();
        let espp = Decimal::from_str("2071.00").unwrap();
        let pension = Decimal::from_str("2000.00").unwrap();
        let investment = Decimal::from_str("9300.00").unwrap();
        let mortgage = Decimal::from_str("13089.85").unwrap();

        let record = IncomeRecord::new(date, salary, espp, pension, investment, mortgage);

        assert_eq!(record.date, date);
        assert_eq!(record.salary, salary);
        assert_eq!(record.espp_contribution, espp);
        assert_eq!(record.pension_contribution, pension);
        assert_eq!(record.investment_amount, investment);
        assert_eq!(record.mortgage_payment, mortgage);

        // Check calculated saving rates
        let expected_savings = espp + pension + investment;
        let expected_rate = expected_savings / salary;
        assert_eq!(record.saving_rate, expected_rate);

        let expected_rate_with_mortgage = (expected_savings + mortgage) / salary;
        assert_eq!(
            record.saving_rate_with_mortgage,
            expected_rate_with_mortgage
        );
    }

    #[test]
    fn test_income_record_total_savings() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 14).unwrap();
        let salary = Decimal::from_str("100000.00").unwrap();
        let espp = Decimal::from_str("2000.00").unwrap();
        let pension = Decimal::from_str("3000.00").unwrap();
        let investment = Decimal::from_str("5000.00").unwrap();
        let mortgage = Decimal::from_str("10000.00").unwrap();

        let record = IncomeRecord::new(date, salary, espp, pension, investment, mortgage);

        assert_eq!(
            record.total_savings(),
            Decimal::from_str("10000.00").unwrap()
        );
        assert_eq!(
            record.total_savings_with_mortgage(),
            Decimal::from_str("20000.00").unwrap()
        );
    }

    #[test]
    fn test_income_record_zero_salary() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 14).unwrap();
        let record = IncomeRecord::new(
            date,
            Decimal::ZERO,
            Decimal::ZERO,
            Decimal::ZERO,
            Decimal::ZERO,
            Decimal::ZERO,
        );

        assert_eq!(record.saving_rate, Decimal::ZERO);
        assert_eq!(record.saving_rate_with_mortgage, Decimal::ZERO);
    }

    #[test]
    fn test_income_record_serialization() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 14).unwrap();
        let salary = Decimal::from_str("50000.00").unwrap();
        let espp = Decimal::from_str("1000.00").unwrap();
        let pension = Decimal::from_str("1500.00").unwrap();
        let investment = Decimal::from_str("2500.00").unwrap();
        let mortgage = Decimal::from_str("5000.00").unwrap();

        let record = IncomeRecord::new(date, salary, espp, pension, investment, mortgage);

        let json = serde_json::to_string(&record).unwrap();
        let deserialized: IncomeRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, record);
    }
}
