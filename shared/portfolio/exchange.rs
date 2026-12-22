use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::Currency;

/// Exchange rate between two currencies on its effective date.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExchangeRate {
    pub date: NaiveDate,
    pub from_currency: Currency,
    pub to_currency: Currency,
    #[serde(serialize_with = "rust_decimal::serde::str::serialize")]
    pub rate: Decimal,
}

impl ExchangeRate {
    /// Create a new exchange rate
    pub fn new(
        date: NaiveDate,
        from_currency: Currency,
        to_currency: Currency,
        rate: Decimal,
    ) -> Self {
        Self {
            date,
            from_currency,
            to_currency,
            rate,
        }
    }

    /// Convert an amount using this exchange rate
    pub fn convert(&self, amount: Decimal) -> Decimal {
        amount * self.rate
    }
}

pub(super) fn rate_between(
    rates: &[ExchangeRate],
    from: Currency,
    to: Currency,
) -> Option<Decimal> {
    if from == to {
        return Some(Decimal::ONE);
    }

    let direct = |from, to| {
        rates
            .iter()
            .find(|rate| {
                rate.from_currency == from && rate.to_currency == to && rate.rate > Decimal::ZERO
            })
            .map(|rate| rate.rate)
    };
    let quote = |from, to| {
        direct(from, to).or_else(|| {
            Decimal::ONE
                .checked_div(direct(to, from)?)
                .filter(|rate| !rate.is_zero())
        })
    };

    quote(from, to).or_else(|| {
        let via = Currency::all()
            .into_iter()
            .find(|&currency| currency != from && currency != to)?;
        quote(from, via)?
            .checked_mul(quote(via, to)?)
            .filter(|rate| !rate.is_zero())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_exchange_rate_new() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let rate = Decimal::from_str("25.0").unwrap();
        let ex_rate = ExchangeRate::new(date, Currency::USD, Currency::CZK, rate);

        assert_eq!(ex_rate.date, date);
        assert_eq!(ex_rate.from_currency, Currency::USD);
        assert_eq!(ex_rate.to_currency, Currency::CZK);
        assert_eq!(ex_rate.rate, rate);
    }

    #[test]
    fn test_exchange_rate_convert() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let rate = Decimal::from_str("25.0").unwrap();
        let ex_rate = ExchangeRate::new(date, Currency::USD, Currency::CZK, rate);

        let amount = Decimal::from_str("100.0").unwrap();
        let converted = ex_rate.convert(amount);
        assert_eq!(converted, Decimal::from_str("2500.0").unwrap());
    }

    #[test]
    fn test_exchange_rate_serialization() {
        let date = NaiveDate::from_ymd_opt(2025, 1, 1).unwrap();
        let rate = Decimal::from_str("1.08").unwrap();
        let ex_rate = ExchangeRate::new(date, Currency::EUR, Currency::USD, rate);

        let json = serde_json::to_string(&ex_rate).unwrap();
        let deserialized: ExchangeRate = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, ex_rate);
    }
}
