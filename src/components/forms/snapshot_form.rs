use chrono::NaiveDate;
use rust_decimal::Decimal;
use std::str::FromStr;
use std::{cell::Cell, rc::Rc};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;
use web_sys::{HtmlElement, HtmlFormElement, HtmlInputElement};
use yew::prelude::*;

use crate::components::forms::PlatformEntryRow;
use crate::models::{Currency, ExchangeRate, PlatformEntry, PortfolioSnapshot};
use crate::services::ExchangeRateService;

const RATE_LOOKUP_TIMEOUT_MS: u32 = 10_000;

fn parse_rate(value: &str) -> Option<Decimal> {
    value
        .trim()
        .parse::<Decimal>()
        .ok()
        .filter(|rate| *rate > Decimal::ZERO)
}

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
    pub on_submit: Callback<(PortfolioSnapshot, Callback<()>)>,
    /// Callback when form is cancelled
    pub on_cancel: Callback<()>,
    /// List of available platforms
    pub platforms: Vec<String>,
    /// Permit third-party exchange rate lookups in browser storage mode.
    #[prop_or(true)]
    pub lookup_rates: bool,
    #[prop_or_default]
    pub derive_invested: bool,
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
            && self.derive_invested == other.derive_invested
            && self.all_snapshots == other.all_snapshots
            && self.on_submit == other.on_submit
            && self.on_cancel == other.on_cancel
            && Rc::ptr_eq(&self.date_exists, &other.date_exists)
    }
}

fn blank_entry(derive_invested: bool) -> PlatformEntry {
    let mut entry = PlatformEntry::new("", Decimal::ZERO, Decimal::ZERO, Currency::CZK);
    if derive_invested {
        entry.invested_amount = None;
    }
    entry
}

#[function_component(SnapshotForm)]
pub fn snapshot_form(props: &SnapshotFormProps) -> Html {
    // Initialize form state from props
    let date_text = use_state(|| {
        props
            .snapshot
            .as_ref()
            .map(|s| s.date)
            .unwrap_or_else(|| chrono::Local::now().date_naive())
            .to_string()
    });

    let entries = use_state(|| {
        props
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.entries.clone())
            .filter(|entries| !entries.is_empty())
            .unwrap_or_else(|| vec![blank_entry(props.derive_invested)])
            .into_iter()
            .enumerate()
            .collect::<Vec<_>>()
    });
    let next_entry_key = use_mut_ref(|| entries.len());

    let exchange_rates = use_state(|| {
        props
            .snapshot
            .as_ref()
            .map(|s| s.exchange_rates.clone())
            .unwrap_or_default()
    });

    let is_editing = props.snapshot.is_some();
    let today = chrono::Local::now().date_naive();
    let date = date_text.parse::<NaiveDate>().ok();
    let date_error = match date {
        None => Some("Enter a valid snapshot date.".to_owned()),
        Some(date) if date > today => Some("Date cannot be in the future.".to_owned()),
        Some(date) if (props.date_exists)(date, is_editing) => {
            Some(format!("A snapshot for {date} already exists."))
        }
        Some(_) => None,
    };
    let form = use_node_ref();
    let platform_to_focus = use_mut_ref(|| None::<usize>);
    {
        let form = form.clone();
        let platform_to_focus = platform_to_focus.clone();
        use_effect_with(entries.len(), move |_| {
            if let Some(index) = platform_to_focus.borrow_mut().take() {
                let target = form
                    .cast::<HtmlFormElement>()
                    .and_then(|form| {
                        form.query_selector(&format!("#platform-{index}"))
                            .ok()
                            .flatten()
                    })
                    .and_then(|element| element.dyn_into::<HtmlElement>().ok());
                if let Some(target) = target {
                    let _ = target.focus();
                }
            }
        });
    }
    let busy = use_mut_ref(|| false);
    let is_saving = use_state(|| false);
    let mounted = use_mut_ref(|| true);
    {
        let mounted = mounted.clone();
        use_effect_with((), move |_| move || *mounted.borrow_mut() = false);
    }
    let is_fetching_rates = use_state(|| false);
    let fetch_error = use_state(|| None::<String>);
    let show_manual_rates = use_state(|| false);
    let manual_rates_heading = use_node_ref();
    {
        let heading = manual_rates_heading.clone();
        use_effect_with(*show_manual_rates, move |open| {
            if *open {
                if let Some(heading) = heading.cast::<HtmlElement>() {
                    let _ = heading.focus();
                }
            }
        });
    }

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
            rates.insert((*from, *to), rate.to_string());
        }
        rates
    });
    let has_invalid_rate = manual_rates
        .values()
        .any(|value| !value.trim().is_empty() && parse_rate(value).is_none());
    let has_valid_rate = manual_rates
        .values()
        .any(|value| parse_rate(value).is_some());

    let on_date_change = {
        let date_text = date_text.clone();
        Callback::from(move |event: Event| {
            let input: HtmlInputElement = event.target_unchecked_into();
            date_text.set(input.value());
        })
    };

    let on_entry_change = {
        let entries = entries.clone();
        Callback::from(move |(index, entry): (usize, PlatformEntry)| {
            let mut rows = (*entries).clone();
            if let Some((_, current)) = rows.get_mut(index) {
                *current = entry;
                entries.set(rows);
            }
        })
    };

    let on_entry_remove = {
        let entries = entries.clone();
        let platform_to_focus = platform_to_focus.clone();
        Callback::from(move |index: usize| {
            let mut rows = (*entries).clone();
            if rows.len() > 1 && index < rows.len() {
                rows.remove(index);
                *platform_to_focus.borrow_mut() = Some(index.min(rows.len() - 1));
                entries.set(rows);
            }
        })
    };

    let on_add_entry = {
        let entries = entries.clone();
        let platform_to_focus = platform_to_focus.clone();
        let derive_invested = props.derive_invested;
        Callback::from(move |_| {
            let mut rows = (*entries).clone();
            let mut key = next_entry_key.borrow_mut();
            *platform_to_focus.borrow_mut() = Some(rows.len());
            rows.push((*key, blank_entry(derive_invested)));
            *key += 1;
            entries.set(rows);
        })
    };

    let save = {
        let busy = busy.clone();
        let is_saving = is_saving.clone();
        let on_submit = props.on_submit.clone();
        Callback::from(move |snapshot| {
            if busy.replace(true) {
                return;
            }
            is_saving.set(true);
            let busy = busy.clone();
            let is_saving = is_saving.clone();
            on_submit.emit((
                snapshot,
                Callback::from(move |_| {
                    busy.replace(false);
                    is_saving.set(false);
                }),
            ));
        })
    };

    let on_submit = {
        let entries = entries.clone();
        let exchange_rates = exchange_rates.clone();
        let date_error = date_error.clone();
        let is_fetching_rates = is_fetching_rates.clone();
        let busy = busy.clone();
        let fetch_error = fetch_error.clone();
        let show_manual = show_manual_rates.clone();
        let save = save.clone();
        let original_date = props.snapshot.as_ref().map(|snapshot| snapshot.date);
        let lookup_rates = props.lookup_rates;

        Callback::from(move |event: SubmitEvent| {
            event.prevent_default();
            if *busy.borrow() || *show_manual || date_error.is_some() {
                return;
            }
            let Some(date) = date else {
                return;
            };
            let draft = PortfolioSnapshot::new(
                date,
                entries.iter().map(|(_, entry)| entry.clone()).collect(),
            );
            if original_date == Some(date) && !exchange_rates.is_empty() {
                save.emit(draft.with_exchange_rates((*exchange_rates).clone()));
                return;
            }
            if !lookup_rates {
                show_manual.set(true);
                return;
            }

            busy.replace(true);
            is_fetching_rates.set(true);
            fetch_error.set(None);

            let waiting = Rc::new(Cell::new(true));
            let timeout = {
                let waiting = waiting.clone();
                let busy = busy.clone();
                let is_fetching_rates = is_fetching_rates.clone();
                let fetch_error = fetch_error.clone();
                let show_manual = show_manual.clone();
                let mounted = mounted.clone();
                gloo::timers::callback::Timeout::new(RATE_LOOKUP_TIMEOUT_MS, move || {
                    if waiting.replace(false) && *mounted.borrow() {
                        busy.replace(false);
                        is_fetching_rates.set(false);
                        fetch_error.set(Some("The exchange rate lookup timed out.".to_owned()));
                        show_manual.set(true);
                    }
                })
            };

            let busy = busy.clone();
            let is_fetching_rates = is_fetching_rates.clone();
            let fetch_error = fetch_error.clone();
            let show_manual = show_manual.clone();
            let save = save.clone();
            let mounted = mounted.clone();
            spawn_local(async move {
                let result = ExchangeRateService::fetch_rates(date).await;
                drop(timeout);
                if !waiting.replace(false) || !*mounted.borrow() {
                    return;
                }
                busy.replace(false);
                is_fetching_rates.set(false);
                match result {
                    Ok(rates) => save.emit(draft.with_exchange_rates(rates)),
                    Err(error) => {
                        fetch_error.set(Some(format!(
                            "Could not fetch exchange rates automatically: {error}"
                        )));
                        show_manual.set(true);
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
            new_rates.insert(pair, value);
            manual_rates.set(new_rates);
        })
    };

    let save_manual = {
        let form = form.clone();
        let entries = entries.clone();
        let date_error = date_error.clone();
        let manual_rates = manual_rates.clone();
        Callback::from(move |include_rates: bool| {
            let Some(date) = date.filter(|_| date_error.is_none()) else {
                return;
            };
            if include_rates && (has_invalid_rate || !has_valid_rate) {
                return;
            }
            if !form
                .cast::<HtmlFormElement>()
                .is_some_and(|form| form.report_validity())
            {
                return;
            }
            let rates = if include_rates {
                manual_rates
                    .iter()
                    .filter_map(|(&(from, to), value)| {
                        parse_rate(value).map(|rate| ExchangeRate::new(date, from, to, rate))
                    })
                    .collect()
            } else {
                vec![]
            };
            let entries = entries.iter().map(|(_, entry)| entry.clone()).collect();
            save.emit(PortfolioSnapshot::new(date, entries).with_exchange_rates(rates));
        })
    };
    let is_busy = *is_saving || *is_fetching_rates;

    // Cancel handler
    let on_cancel_click = {
        let on_cancel = props.on_cancel.clone();
        Callback::from(move |_| {
            on_cancel.emit(());
        })
    };

    html! {
        <form ref={form} onsubmit={on_submit}>
            <fieldset class="card mb-4" disabled={is_busy}>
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
                            value={(*date_text).clone()}
                            aria-invalid={date_error.as_ref().map(|_| "true")}
                            aria-describedby={date_error.as_ref().map(|_| "snapshot-date-error")}
                            onchange={on_date_change}
                            required={true}
                            max={today.to_string()}
                        />
                        {if let Some(error) = date_error.as_ref() {
                            html! {
                                <div class="invalid-feedback d-block" id="snapshot-date-error" role="status">
                                    {error}
                                </div>
                            }
                        } else {
                            html! {}
                        }}
                    </div>

                    // Platform entries
                    <div class="mb-3">
                        <h2 class="h5">{"Platform entries"}</h2>
                        if props.derive_invested {
                            <p class="form-text">{"Leave Invested blank to use recorded cash flows from the last saved amount."}</p>
                        }
                        {for entries.iter().enumerate().map(|(index, (key, entry))| {
                            let mut entry = entry.clone();
                            if props.snapshot.as_ref().map(|snapshot| snapshot.date) != date {
                                entry.invested_from_cash_flows = None;
                            }
                            html! {
                                <PlatformEntryRow
                                    key={key.to_string()}
                                    entry={entry}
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
                            {"Add Platform"}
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
                                    <h2 class="h6 mb-2" tabindex="-1" ref={manual_rates_heading}>
                                        {if props.lookup_rates { "Exchange Rate Fetch Failed" } else { "Exchange Rates" }}
                                    </h2>
                                    {fetch_error.as_ref().map(|error| html! {
                                        <p class="mb-2 mt-2" role="status"><small>{error}</small></p>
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
                                        let current_rate = manual_rates.get(&pair).cloned().unwrap_or_default();
                                        let invalid = !current_rate.trim().is_empty() && parse_rate(&current_rate).is_none();
                                        let avg_rate = average_rates.get(&pair);
                                        let input_id = format!("manual-{}-{}", from.code(), to.code());
                                        let error_id = format!("{input_id}-error");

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
                                                    type="text"
                                                    inputmode="decimal"
                                                    class={classes!("form-control", invalid.then_some("is-invalid"))}
                                                    id={input_id}
                                                    value={current_rate}
                                                    oninput={on_change}
                                                    aria-invalid={invalid.then_some("true")}
                                                    aria-describedby={invalid.then_some(error_id.clone())}
                                                />
                                                if invalid {
                                                    <div class="invalid-feedback" id={error_id}>{"Enter a positive rate using a decimal point, or clear this field."}</div>
                                                }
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
                                        class="btn btn-sm btn-primary"
                                        onclick={save_manual.reform(|_| true)}
                                        disabled={date_error.is_some() || has_invalid_rate || !has_valid_rate || entries.iter().any(|(_, entry)| entry.platform.is_empty())}
                                    >
                                        {"Save with These Rates"}
                                    </button>
                                    <button
                                        type="button"
                                        class="btn btn-sm btn-outline-secondary"
                                        onclick={save_manual.reform(|_| false)}
                                        disabled={date_error.is_some() || entries.iter().any(|(_, entry)| entry.platform.is_empty())}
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
                                    {format!(
                                        "Exchange rates ({} → targets) will be fetched automatically from exchangerate.host or ECB when saving.",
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
                        <button type="button" class="btn btn-secondary" onclick={on_cancel_click}>{"Cancel"}</button>
                        if !*show_manual_rates {
                            <button type="submit" class="btn btn-primary" disabled={date_error.is_some()}>
                                {if is_editing { "Update Snapshot" } else { "Save Snapshot" }}
                            </button>
                        }
                    </div>
                </div>
            </fieldset>
            if *is_saving {
                <p class="text-body-secondary" role="status">{"Saving snapshot…"}</p>
            }
        </form>
    }
}
