use chrono::{Datelike, NaiveDate, Utc};
use gloo::storage::{LocalStorage, Storage as _};
use reqwest;
use serde::{Deserialize, Serialize};

use crate::{
    ecb_rates::{parse_history, ECB_HISTORY_URL},
    models::{Currency, ExchangeRate},
};

const RATE_LIMIT_KEY: &str = "worthly_exchange_rate_usage";
const MONTHLY_REQUEST_LIMIT: u32 = 100;

/// Track monthly API usage for rate limiting
#[derive(Debug, Clone, Serialize, Deserialize)]
struct RateLimitTracker {
    month: String, // Format: "YYYY-MM"
    count: u32,
}

impl RateLimitTracker {
    fn current_month() -> String {
        let now = Utc::now();
        format!("{}-{:02}", now.year(), now.month())
    }

    fn load() -> Self {
        match LocalStorage::get::<Self>(RATE_LIMIT_KEY) {
            Ok(tracker) => {
                // Reset if new month
                if tracker.month != Self::current_month() {
                    Self {
                        month: Self::current_month(),
                        count: 0,
                    }
                } else {
                    tracker
                }
            }
            Err(_) => Self {
                month: Self::current_month(),
                count: 0,
            },
        }
    }

    fn save(&self) {
        if let Err(e) = LocalStorage::set(RATE_LIMIT_KEY, self) {
            log::error!("Failed to save rate limit tracker: {:?}", e);
        }
    }

    fn can_make_request(&self) -> bool {
        self.count < MONTHLY_REQUEST_LIMIT
    }

    fn increment(&mut self) {
        self.count += 1;
        self.save();
    }

    fn remaining(&self) -> u32 {
        MONTHLY_REQUEST_LIMIT.saturating_sub(self.count)
    }
}

/// Response from exchangerate.host API
#[derive(Debug, Deserialize)]
struct ExchangeRateHostResponse {
    base: Option<String>,
    date: String,
    rates: std::collections::HashMap<String, f64>,
}

/// Service for fetching exchange rates from multiple sources
pub struct ExchangeRateService;

impl ExchangeRateService {
    /// Fetch exchange rates for a given date (base currency to all target currencies)
    /// Base and target currencies are defined in Currency::base_currency() and Currency::target_currencies()
    pub async fn fetch_rates(date: NaiveDate) -> Result<Vec<ExchangeRate>, String> {
        let mut tracker = RateLimitTracker::load();

        log::info!(
            "Fetching exchange rates for {}. Remaining requests this month: {}",
            date,
            tracker.remaining()
        );

        // Try exchangerate.host first if we have requests left
        if tracker.can_make_request() {
            match Self::fetch_from_exchangerate_host(date).await {
                Ok(rates) => {
                    tracker.increment();
                    log::info!(
                        "Successfully fetched rates from exchangerate.host. Remaining: {}",
                        tracker.remaining()
                    );
                    return Ok(rates);
                }
                Err(e) => {
                    log::warn!("exchangerate.host failed: {}. Falling back to ECB...", e);
                }
            }
        } else {
            log::info!(
                "Rate limit reached ({}/{} this month). Using ECB fallback.",
                tracker.count,
                MONTHLY_REQUEST_LIMIT
            );
        }

        // Fallback to ECB
        Self::fetch_from_ecb(date).await
    }

    /// Fetch from exchangerate.host (primary source)
    async fn fetch_from_exchangerate_host(date: NaiveDate) -> Result<Vec<ExchangeRate>, String> {
        let date_str = date.format("%Y-%m-%d").to_string();
        let base = Currency::base_currency();
        let targets = Currency::target_currencies();

        // Build symbols parameter dynamically
        let symbols = targets
            .iter()
            .map(|c| c.code())
            .collect::<Vec<_>>()
            .join(",");

        let url = format!(
            "https://api.exchangerate.host/{}?base={}&symbols={}",
            date_str,
            base.code(),
            symbols
        );

        log::debug!("Fetching from exchangerate.host: {}", url);

        let response = reqwest::get(&url)
            .await
            .map_err(|e| format!("Network error: {}", e))?;

        if !response.status().is_success() {
            return Err(format!("HTTP error: {}", response.status()));
        }

        let data: ExchangeRateHostResponse = response
            .json()
            .await
            .map_err(|e| format!("JSON parse error: {}", e))?;

        // Convert to our ExchangeRate model - dynamically for all target currencies
        let mut rates = Vec::new();

        for target in targets {
            if let Some(&rate_value) = data.rates.get(target.code()) {
                rates.push(ExchangeRate::new(
                    date,
                    base,
                    target,
                    rust_decimal::Decimal::try_from(rate_value)
                        .map_err(|e| format!("Invalid {} rate: {}", target.code(), e))?,
                ));
            }
        }

        if rates.is_empty() {
            return Err("No rates returned from API".to_string());
        }

        Ok(rates)
    }

    /// Fetch from ECB XML feed (fallback source)
    async fn fetch_from_ecb(date: NaiveDate) -> Result<Vec<ExchangeRate>, String> {
        let url = ECB_HISTORY_URL;

        log::debug!("Fetching from ECB: {}", url);

        let response = reqwest::get(url)
            .await
            .map_err(|e| format!("Network error: {}", e))?;

        if !response.status().is_success() {
            return Err(format!("HTTP error: {}", response.status()));
        }

        let xml_text = response
            .text()
            .await
            .map_err(|e| format!("Failed to read response: {}", e))?;

        Self::parse_ecb_xml(&xml_text, date)
    }

    /// Parse ECB XML to extract rates for specific date
    fn parse_ecb_xml(xml: &str, target_date: NaiveDate) -> Result<Vec<ExchangeRate>, String> {
        let history = parse_history(xml).ok_or("Could not read the ECB reference rates")?;
        let base = Currency::base_currency();
        let rates: Vec<_> = Currency::target_currencies()
            .into_iter()
            .filter_map(|target| {
                let rate = *history.get(&target_date)?.get(target.code())?;
                Some(ExchangeRate::new(target_date, base, target, rate))
            })
            .collect();

        if rates.is_empty() {
            return Err(format!(
                "No rates found for date {} in ECB data",
                target_date
            ));
        }
        Ok(rates)
    }

    /// Get current rate limit status (for UI display)
    pub fn get_rate_limit_info() -> (u32, u32) {
        let tracker = RateLimitTracker::load();
        (tracker.count, MONTHLY_REQUEST_LIMIT)
    }

    /// Check if we can make a request without actually making it
    pub fn can_fetch() -> bool {
        RateLimitTracker::load().can_make_request()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_arch = "wasm32")]
    #[test]
    fn test_rate_limit_tracker() {
        let mut tracker = RateLimitTracker {
            month: "2025-01".to_string(),
            count: 0,
        };

        assert!(tracker.can_make_request());
        assert_eq!(tracker.remaining(), 100);

        tracker.increment();
        assert_eq!(tracker.count, 1);
        assert_eq!(tracker.remaining(), 99);
    }

    #[cfg(target_arch = "wasm32")]
    #[test]
    fn test_rate_limit_at_boundary() {
        let mut tracker = RateLimitTracker {
            month: "2025-01".to_string(),
            count: 99,
        };

        assert!(tracker.can_make_request());
        tracker.increment();
        assert!(!tracker.can_make_request());
        assert_eq!(tracker.remaining(), 0);
    }
}
