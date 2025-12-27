use chrono::{Datelike, NaiveDate};
use js_sys::{Array, Date as JsDate, Object, Reflect};
use rust_decimal::Decimal;
use wasm_bindgen::JsValue;

use crate::models::{Currency, PortfolioSnapshot};

/// Dashboard statistics and calculations
pub struct DashboardStats {
    pub current_value: Decimal,
    pub current_currency: Currency,
    pub monthly_change: Decimal,
    pub monthly_change_percent: Decimal,
    pub ytd_change: Decimal,
    pub ytd_change_percent: Decimal,
    pub total_invested: Decimal,
    pub total_gain_loss: Decimal,
    pub total_gain_loss_percent: Decimal,
}

impl DashboardStats {
    /// Calculate dashboard statistics from current and previous snapshots
    pub fn calculate(
        current: &PortfolioSnapshot,
        previous: &PortfolioSnapshot,
        currency: Currency,
    ) -> Self {
        // Use Option and unwrap_or to handle missing exchange rates gracefully
        let current_value = current
            .total_value_in_currency(currency)
            .unwrap_or(Decimal::ZERO);
        let previous_value = previous
            .total_value_in_currency(currency)
            .unwrap_or(Decimal::ZERO);
        let total_invested = current
            .total_invested_in_currency(currency)
            .unwrap_or(Decimal::ZERO);

        // Monthly change
        let monthly_change = current_value - previous_value;
        let monthly_change_percent = if previous_value > Decimal::ZERO {
            (monthly_change / previous_value) * Decimal::from(100)
        } else {
            Decimal::ZERO
        };

        // YTD change (for now, use previous as base - in real impl would use Jan 1st snapshot)
        let ytd_change = monthly_change; // Simplified for mock
        let ytd_change_percent = monthly_change_percent; // Simplified for mock

        // Total gain/loss
        let total_gain_loss = current
            .total_profit_loss_in_currency(currency)
            .unwrap_or(Decimal::ZERO);
        let total_gain_loss_percent = current
            .total_profit_loss_percent(currency)
            .unwrap_or(Decimal::ZERO);

        Self {
            current_value,
            current_currency: currency,
            monthly_change,
            monthly_change_percent,
            ytd_change,
            ytd_change_percent,
            total_invested,
            total_gain_loss,
            total_gain_loss_percent,
        }
    }

    /// Format a decimal as currency string
    pub fn format_currency(&self, amount: Decimal) -> String {
        format!(
            "{} {}",
            Self::format_decimal(amount),
            self.current_currency.symbol()
        )
    }

    /// Format a decimal with thousands separators
    pub fn format_decimal(amount: Decimal) -> String {
        let is_negative = amount < Decimal::ZERO;
        let abs_amount = amount.abs();

        let s = abs_amount.to_string();
        let parts: Vec<&str> = s.split('.').collect();
        let integer_part = parts[0];
        let decimal_part = parts.get(1).unwrap_or(&"00");

        // Add thousands separators
        let mut result = String::new();
        for (i, c) in integer_part.chars().rev().enumerate() {
            if i > 0 && i % 3 == 0 {
                result.push(',');
            }
            result.push(c);
        }
        let formatted_integer: String = result.chars().rev().collect();

        let formatted = format!(
            "{}.{:0<2}",
            formatted_integer,
            &decimal_part[..decimal_part.len().min(2)]
        );

        if is_negative {
            format!("-{}", formatted)
        } else {
            formatted
        }
    }

    /// Format percentage with sign
    pub fn format_percent(percent: Decimal) -> String {
        let formatted = Self::format_decimal(percent.abs());
        let sign = if percent >= Decimal::ZERO { "+" } else { "-" };
        format!("{}{}%", sign, formatted)
    }
}

/// Helper to get year-to-date start date
pub fn ytd_start_date(current_date: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(current_date.year(), 1, 1).unwrap()
}

/// Format a date using the browser's locale preferences
pub fn format_date_locale(date: NaiveDate) -> String {
    // Convert chrono::NaiveDate to JavaScript Date
    let js_date = JsDate::new_0();
    js_date.set_full_year(date.year() as u32);
    js_date.set_month((date.month() - 1) as u32); // JavaScript months are 0-indexed
    js_date.set_date(date.day());

    // Create options for date formatting (long format: Month Day, Year)
    let options = Object::new();
    let _ = Reflect::set(
        &options,
        &JsValue::from_str("year"),
        &JsValue::from_str("numeric"),
    );
    let _ = Reflect::set(
        &options,
        &JsValue::from_str("month"),
        &JsValue::from_str("long"),
    );
    let _ = Reflect::set(
        &options,
        &JsValue::from_str("day"),
        &JsValue::from_str("numeric"),
    );

    // Get browser locale and format the date
    match format_date_with_intl(&js_date, &options) {
        Ok(formatted) => formatted,
        Err(_) => {
            // Fallback to ISO format if Intl API fails
            date.format("%Y-%m-%d").to_string()
        }
    }
}

/// Format a date using JavaScript's Intl.DateTimeFormat API
fn format_date_with_intl(date: &JsDate, options: &Object) -> Result<String, JsValue> {
    // Get Intl.DateTimeFormat constructor
    let intl = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("Intl"))?;
    let date_time_format = js_sys::Reflect::get(&intl, &JsValue::from_str("DateTimeFormat"))?;

    // Create a new DateTimeFormat instance with browser locale
    let args = Array::new();
    args.push(&JsValue::undefined()); // undefined = use browser locale
    args.push(&options.into());

    let formatter = js_sys::Reflect::construct(&date_time_format.into(), &args)?;

    // Format the date
    let format_method = js_sys::Reflect::get(&formatter, &JsValue::from_str("format"))?;
    let format_fn: js_sys::Function = format_method.into();
    let result = format_fn.call1(&formatter, date)?;

    Ok(result
        .as_string()
        .unwrap_or_else(|| "Invalid date".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_format_decimal() {
        assert_eq!(
            DashboardStats::format_decimal(Decimal::from_str("1234567.89").unwrap()),
            "1,234,567.89"
        );
        assert_eq!(
            DashboardStats::format_decimal(Decimal::from_str("1000").unwrap()),
            "1,000.00"
        );
        assert_eq!(
            DashboardStats::format_decimal(Decimal::from_str("500.5").unwrap()),
            "500.50"
        );
    }

    #[test]
    fn test_format_percent() {
        assert_eq!(
            DashboardStats::format_percent(Decimal::from_str("15.5").unwrap()),
            "+15.50%"
        );
        assert_eq!(
            DashboardStats::format_percent(Decimal::from_str("-5.25").unwrap()),
            "-5.25%"
        );
        assert_eq!(DashboardStats::format_percent(Decimal::ZERO), "+0.00%");
    }

    #[test]
    fn test_ytd_start_date() {
        let current = NaiveDate::from_ymd_opt(2025, 12, 20).unwrap();
        let ytd_start = ytd_start_date(current);
        assert_eq!(ytd_start, NaiveDate::from_ymd_opt(2025, 1, 1).unwrap());
    }
}
