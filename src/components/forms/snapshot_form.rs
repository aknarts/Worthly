use chrono::NaiveDate;
use rust_decimal::Decimal;
use std::rc::Rc;
use std::str::FromStr;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlInputElement;
use yew::prelude::*;

use crate::components::forms::PlatformEntryRow;
use crate::models::{Currency, ExchangeRate, PlatformEntry, PortfolioSnapshot};
use crate::services::ExchangeRateService;

/// Calculate average exchange rates from existing snapshots for each currency pair
fn calculate_average_rates(
    snapshots: &[PortfolioSnapshot],
) -> std::collections::HashMap<(Currency, Currency), Decimal> {
    use std::collections::HashMap;

    let mut sums: HashMap<(Currency, Currency), Decimal> = HashMap::new();
    let mut counts: HashMap<(Currency, Currency), u32> = HashMap::new();

    for snapshot in snapshots {
        for rate in &snapshot.exchange_rates {
            let pair = (rate.from_currency, rate.to_currency);
            *sums.entry(pair).or_insert(Decimal::ZERO) += rate.rate;
            *counts.entry(pair).or_insert(0) += 1;
        }
    }

    sums.into_iter()
        .filter_map(|(pair, sum)| {
            counts
                .get(&pair)
                .map(|&count| (pair, sum / Decimal::from(count)))
        })
        .collect()
}

/// Get default rate for a currency pair (fallback when no historical data)
fn default_rate_for_pair(from: Currency, to: Currency) -> Decimal {
    // Simple defaults - these are rough approximations
    match (from, to) {
        (Currency::EUR, Currency::USD) => Decimal::from_str("1.10").unwrap(),
        (Currency::EUR, Currency::CZK) => Decimal::from_str("25.0").unwrap(),
        (Currency::USD, Currency::EUR) => Decimal::from_str("0.91").unwrap(),
        (Currency::USD, Currency::CZK) => Decimal::from_str("22.7").unwrap(),
        (Currency::CZK, Currency::EUR) => Decimal::from_str("0.04").unwrap(),
        (Currency::CZK, Currency::USD) => Decimal::from_str("0.044").unwrap(),
        _ => Decimal::ONE, // Same currency
    }
}

/// Get the browser's language/locale from navigator.language
fn get_browser_language() -> String {
    // Use js_sys to access navigator.language
    if let Ok(window) = js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("window")) {
        if let Ok(navigator) = js_sys::Reflect::get(&window, &JsValue::from_str("navigator")) {
            if let Ok(language) = js_sys::Reflect::get(&navigator, &JsValue::from_str("language")) {
                if let Some(lang_str) = language.as_string() {
                    return lang_str;
                }
            }
        }
    }

    // Fallback to "en" if we can't get the language
    "en".to_string()
}

#[derive(Properties)]
pub struct SnapshotFormProps {
    /// Optional existing snapshot to edit
    #[prop_or_default]
    pub snapshot: Option<PortfolioSnapshot>,
    /// Callback when form is submitted with valid data
    pub on_submit: Callback<PortfolioSnapshot>,
    /// Callback when form is cancelled
    pub on_cancel: Callback<()>,
    /// List of available platforms
    pub platforms: Vec<String>,
    /// Permit third-party exchange rate lookups in browser storage mode.
    #[prop_or(true)]
    pub lookup_rates: bool,
    /// Function to check if a snapshot exists for a given date (returns true if exists)
    pub date_exists: Rc<dyn Fn(NaiveDate, bool) -> bool>, // (date, is_editing) -> bool
    /// All existing snapshots (for calculating average exchange rates)
    #[prop_or_default]
    pub all_snapshots: Vec<PortfolioSnapshot>,
}

impl PartialEq for SnapshotFormProps {
    fn eq(&self, other: &Self) -> bool {
        self.snapshot == other.snapshot
            && self.platforms == other.platforms
            && self.lookup_rates == other.lookup_rates
            && self.all_snapshots == other.all_snapshots
        // Skip comparing callbacks and function pointers
    }
}

#[function_component(SnapshotForm)]
pub fn snapshot_form(props: &SnapshotFormProps) -> Html {
    // Initialize form state from props
    let date = use_state(|| {
        props
            .snapshot
            .as_ref()
            .map(|s| s.date)
            .unwrap_or_else(|| chrono::Local::now().date_naive())
    });

    let entries = use_state(|| {
        props
            .snapshot
            .as_ref()
            .map(|s| s.entries.clone())
            .unwrap_or_else(|| {
                vec![PlatformEntry::new(
                    "",
                    Decimal::ZERO,
                    Decimal::ZERO,
                    Currency::CZK,
                )]
            })
    });

    let exchange_rates = use_state(|| {
        props
            .snapshot
            .as_ref()
            .map(|s| s.exchange_rates.clone())
            .unwrap_or_default()
    });

    let date_error = use_state(|| None::<String>);
    let is_editing = props.snapshot.is_some();
    let is_fetching_rates = use_state(|| false);
    let fetch_error = use_state(|| None::<String>);
    let show_manual_rates = use_state(|| false);

    // Calculate average rates from existing snapshots
    let average_rates = calculate_average_rates(&props.all_snapshots);

    // Get required currency pairs
    let required_pairs = if props.lookup_rates {
        Currency::required_pairs()
    } else {
        Currency::all()
            .into_iter()
            .flat_map(|from| {
                Currency::all()
                    .into_iter()
                    .filter(move |to| *to != from)
                    .map(move |to| (from, to))
            })
            .collect()
    };

    // Manual rate input state - initialize with averages or defaults
    let manual_rates = use_state(|| {
        let mut rates = std::collections::HashMap::new();
        if !props.lookup_rates {
            return rates;
        }
        for (from, to) in &required_pairs {
            let rate = average_rates
                .get(&(*from, *to))
                .copied()
                .unwrap_or_else(|| default_rate_for_pair(*from, *to));
            rates.insert((*from, *to), rate);
        }
        rates
    });

    // Date input handler
    let on_date_change = {
        let date = date.clone();
        let date_error = date_error.clone();
        let date_exists = props.date_exists.clone();

        Callback::from(move |e: Event| {
            let input: HtmlInputElement = e.target_unchecked_into();
            let date_str = input.value();

            match NaiveDate::parse_from_str(&date_str, "%Y-%m-%d") {
                Ok(new_date) => {
                    // Check if date already exists
                    if (date_exists)(new_date, is_editing) {
                        date_error.set(Some(format!(
                            "A snapshot for {} already exists",
                            new_date.format("%Y-%m-%d")
                        )));
                    } else if new_date > chrono::Local::now().date_naive() {
                        date_error.set(Some("Date cannot be in the future".to_string()));
                    } else {
                        date_error.set(None);
                        date.set(new_date);
                    }
                }
                Err(_) => {
                    date_error.set(Some("Invalid date format".to_string()));
                }
            }
        })
    };

    // Entry change handler
    let on_entry_change = {
        let entries = entries.clone();
        Callback::from(move |(index, entry): (usize, PlatformEntry)| {
            let mut new_entries = (*entries).clone();
            if index < new_entries.len() {
                new_entries[index] = entry;
                entries.set(new_entries);
            }
        })
    };

    // Remove entry handler
    let on_entry_remove = {
        let entries = entries.clone();
        Callback::from(move |index: usize| {
            let mut new_entries = (*entries).clone();
            if index < new_entries.len() {
                new_entries.remove(index);
                entries.set(new_entries);
            }
        })
    };

    // Add new entry handler
    let on_add_entry = {
        let entries = entries.clone();
        Callback::from(move |_| {
            let mut new_entries = (*entries).clone();
            new_entries.push(PlatformEntry::new(
                "",
                Decimal::ZERO,
                Decimal::ZERO,
                Currency::CZK,
            ));
            entries.set(new_entries);
        })
    };

    // Form submit handler
    let on_submit = {
        let date = date.clone();
        let entries = entries.clone();
        let exchange_rates = exchange_rates.clone();
        let on_submit_callback = props.on_submit.clone();
        let date_error = date_error.clone();
        let is_fetching_rates = is_fetching_rates.clone();
        let fetch_error = fetch_error.clone();
        let show_manual = show_manual_rates.clone();
        let original_date = props.snapshot.as_ref().map(|snapshot| snapshot.date);
        let lookup_rates = props.lookup_rates;

        Callback::from(move |e: SubmitEvent| {
            e.prevent_default();

            // Validate
            if date_error.is_some() {
                return;
            }

            // Don't submit if already fetching
            if *is_fetching_rates {
                return;
            }

            let date_value = *date;
            let entries_value = (*entries).clone();
            if original_date == Some(date_value) && !exchange_rates.is_empty() {
                on_submit_callback.emit(
                    PortfolioSnapshot::new(date_value, entries_value)
                        .with_exchange_rates((*exchange_rates).clone()),
                );
                return;
            }
            if !lookup_rates {
                show_manual.set(true);
                return;
            }
            let on_submit = on_submit_callback.clone();
            let is_fetching = is_fetching_rates.clone();
            let error = fetch_error.clone();
            let show_manual_form = show_manual.clone();

            // Spawn async task to fetch exchange rates
            spawn_local(async move {
                is_fetching.set(true);
                error.set(None);

                // Fetch exchange rates
                match ExchangeRateService::fetch_rates(date_value).await {
                    Ok(rates) => {
                        log::info!("Successfully fetched {} exchange rates", rates.len());

                        // Create snapshot with fetched rates
                        let snapshot = PortfolioSnapshot::new(date_value, entries_value)
                            .with_exchange_rates(rates);

                        is_fetching.set(false);
                        on_submit.emit(snapshot);
                    }
                    Err(e) => {
                        log::error!("Failed to fetch exchange rates: {}", e);
                        error.set(Some(format!(
                            "Could not fetch exchange rates automatically: {}",
                            e
                        )));
                        is_fetching.set(false);

                        // Show manual input form instead of immediately submitting
                        show_manual_form.set(true);
                    }
                }
            });
        })
    };

    // Manual rate input handler - single handler for all currency pairs
    let on_manual_rate_change = {
        let manual_rates = manual_rates.clone();
        Callback::from(move |(pair, value): ((Currency, Currency), String)| {
            let mut new_rates = (*manual_rates).clone();
            if let Some(decimal_value) = Decimal::from_str(&value)
                .ok()
                .filter(|rate| *rate > Decimal::ZERO)
            {
                new_rates.insert(pair, decimal_value);
            } else {
                new_rates.remove(&pair);
            }
            manual_rates.set(new_rates);
        })
    };

    // Submit with manual rates
    let on_submit_with_manual_rates = {
        let date = date.clone();
        let entries = entries.clone();
        let manual_rates = manual_rates.clone();
        let on_submit = props.on_submit.clone();

        Callback::from(move |_| {
            let date_value = *date;
            let entries_value = (*entries).clone();

            // Create manual exchange rates from the HashMap
            let rates: Vec<ExchangeRate> = manual_rates
                .iter()
                .map(|(&(from, to), &rate)| ExchangeRate::new(date_value, from, to, rate))
                .collect();

            let snapshot =
                PortfolioSnapshot::new(date_value, entries_value).with_exchange_rates(rates);

            on_submit.emit(snapshot);
        })
    };

    // Skip manual rates (submit without rates)
    let on_skip_manual_rates = {
        let date = date.clone();
        let entries = entries.clone();
        let on_submit = props.on_submit.clone();

        Callback::from(move |_| {
            let date_value = *date;
            let entries_value = (*entries).clone();

            let snapshot =
                PortfolioSnapshot::new(date_value, entries_value).with_exchange_rates(vec![]);

            on_submit.emit(snapshot);
        })
    };

    // Cancel handler
    let on_cancel_click = {
        let on_cancel = props.on_cancel.clone();
        Callback::from(move |_| {
            on_cancel.emit(());
        })
    };

    html! {
        <form class="snapshot-form" onsubmit={on_submit}>
            <div class="card mb-4">
                <div class="card-header">
                    <h5 class="mb-0">
                        {if is_editing { "Edit Snapshot" } else { "Add New Snapshot" }}
                    </h5>
                </div>
                <div class="card-body">
                    // Date input
                    <div class="mb-4">
                        <label for="snapshot-date" class="form-label">
                            {"Date"}
                            <span class="text-danger">{" *"}</span>
                        </label>
                        <input
                            type="date"
                            class={if date_error.is_some() { "form-control is-invalid" } else { "form-control" }}
                            id="snapshot-date"
                            lang={get_browser_language()}
                            value={date.format("%Y-%m-%d").to_string()}
                            onchange={on_date_change}
                            required={true}
                            max={chrono::Local::now().date_naive().format("%Y-%m-%d").to_string()}
                        />
                        {if let Some(error) = (*date_error).as_ref() {
                            html! {
                                <div class="invalid-feedback d-block">
                                    {error}
                                </div>
                            }
                        } else {
                            html! {}
                        }}
                    </div>

                    // Platform entries
                    <div class="mb-3">
                        <label class="form-label fw-bold">{"Platform Entries"}</label>
                        {for entries.iter().enumerate().map(|(index, entry)| {
                            html! {
                                <PlatformEntryRow
                                    entry={entry.clone()}
                                    index={index}
                                    on_change={on_entry_change.clone()}
                                    on_remove={on_entry_remove.clone()}
                                    platforms={props.platforms.clone()}
                                    removable={entries.len() > 1}
                                />
                            }
                        })}
                    </div>

                    // Add platform button
                    <div class="mb-3">
                        <button
                            type="button"
                            class="btn btn-outline-primary"
                            onclick={on_add_entry}
                        >
                            <i class="bi bi-plus-circle"></i>
                            {" Add Platform"}
                        </button>
                    </div>

                    // Exchange rates info and status
                    {if *is_fetching_rates {
                        html! {
                            <div class="alert alert-info">
                                <div class="d-flex align-items-center">
                                    <div class="spinner-border spinner-border-sm me-2" role="status">
                                        <span class="visually-hidden">{"Loading..."}</span>
                                    </div>
                                    <small>{format!("Fetching exchange rates from exchangerate.host ({}-based) or ECB...", Currency::base_currency().code())}</small>
                                </div>
                            </div>
                        }
                    } else if *show_manual_rates {
                        html! {
                            <div class="alert alert-warning">
                                <div class="mb-3">
                                    <strong>
                                        <i class="bi bi-exclamation-triangle me-2"></i>
                                        {if props.lookup_rates { "Exchange Rate Fetch Failed" } else { "Exchange Rates" }}
                                    </strong>
                                    {fetch_error.as_ref().map(|error| html! {
                                        <p class="mb-2 mt-2"><small>{error}</small></p>
                                    }).unwrap_or_default()}
                                    <p class="mb-3">
                                        <small>
                                            {"Enter exchange rates manually or skip to save without rates."}
                                            {if !props.lookup_rates {
                                                ""
                                            } else if !average_rates.is_empty() {
                                                " Values below are pre-filled with averages from your existing snapshots."
                                            } else {
                                                " Default rates are shown below."
                                            }}
                                        </small>
                                    </p>
                                </div>

                                <div class="row g-3 mb-3">
                                    {for required_pairs.iter().map(|(from, to)| {
                                        let pair = (*from, *to);
                                        let current_rate = manual_rates.get(&pair).map(ToString::to_string).unwrap_or_default();
                                        let avg_rate = average_rates.get(&pair);
                                        let input_id = format!("manual-{}-{}", from.code(), to.code());

                                        let on_change = {
                                            let on_manual_rate_change = on_manual_rate_change.clone();
                                            let pair = pair;
                                            Callback::from(move |e: InputEvent| {
                                                let input: HtmlInputElement = e.target_unchecked_into();
                                                on_manual_rate_change.emit((pair, input.value()));
                                            })
                                        };

                                        html! {
                                            <div class="col-md-6">
                                                <label for={input_id.clone()} class="form-label">
                                                    {format!("{} → {} Rate", from.code(), to.code())}
                                                </label>
                                                <input
                                                    type="number"
                                                    step="any"
                                                    min="0"
                                                    class="form-control"
                                                    id={input_id}
                                                    value={current_rate}
                                                    oninput={on_change}
                                                />
                                                <small class="form-text text-muted">
                                                    {if let Some(&avg) = avg_rate {
                                                        format!("Average from existing: {:.4}", avg)
                                                    } else if props.lookup_rates {
                                                        "No historical data (using default)".to_string()
                                                    } else {
                                                        String::new()
                                                    }}
                                                </small>
                                            </div>
                                        }
                                    })}
                                </div>

                                <div class="d-flex flex-wrap gap-2">
                                    <button
                                        type="button"
                                        class="btn btn-sm btn-success"
                                        onclick={on_submit_with_manual_rates}
                                        disabled={date_error.is_some() || manual_rates.is_empty() || entries.iter().any(|entry| entry.platform.is_empty())}
                                    >
                                        <i class="bi bi-check-circle me-1"></i>
                                        {"Save with These Rates"}
                                    </button>
                                    <button
                                        type="button"
                                        class="btn btn-sm btn-outline-secondary"
                                        onclick={on_skip_manual_rates}
                                        disabled={date_error.is_some() || entries.iter().any(|entry| entry.platform.is_empty())}
                                    >
                                        {"Skip & Save Without Rates"}
                                    </button>
                                </div>
                            </div>
                        }
                    } else if props.lookup_rates {
                        html! {
                            <div class="alert alert-info">
                                <small>
                                    <i class="bi bi-info-circle"></i>
                                    {format!(
                                        " Exchange rates ({} → targets) will be fetched automatically from exchangerate.host or ECB when saving.",
                                        Currency::base_currency().code()
                                    )}
                                </small>
                            </div>
                        }
                    } else {
                        html! {}
                    }}
                </div>

                // Form actions
                <div class="card-footer">
                    <div class="d-flex flex-wrap gap-2 justify-content-end">
                        <button
                            type="button"
                            class="btn btn-secondary"
                            onclick={on_cancel_click}
                        >
                            {"Cancel"}
                        </button>
                        <button
                            type="submit"
                            class="btn btn-primary"
                            disabled={date_error.is_some() || *is_fetching_rates}
                        >
                            {if *is_fetching_rates {
                                html! {
                                    <>
                                        <span class="spinner-border spinner-border-sm me-2" role="status">
                                            <span class="visually-hidden">{"Loading..."}</span>
                                        </span>
                                        {"Fetching rates..."}
                                    </>
                                }
                            } else if is_editing {
                                html! { "Update Snapshot" }
                            } else {
                                html! { "Save Snapshot" }
                            }}
                        </button>
                    </div>
                </div>
            </div>
        </form>
    }
}
