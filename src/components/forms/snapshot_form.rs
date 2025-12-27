use chrono::NaiveDate;
use rust_decimal::Decimal;
use std::rc::Rc;
use web_sys::HtmlInputElement;
use yew::prelude::*;

use crate::components::forms::PlatformEntryRow;
use crate::models::{Currency, PlatformEntry, PortfolioSnapshot};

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
    /// Function to check if a snapshot exists for a given date (returns true if exists)
    pub date_exists: Rc<dyn Fn(NaiveDate, bool) -> bool>, // (date, is_editing) -> bool
}

impl PartialEq for SnapshotFormProps {
    fn eq(&self, other: &Self) -> bool {
        self.snapshot == other.snapshot && self.platforms == other.platforms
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
        let on_submit = props.on_submit.clone();
        let date_error = date_error.clone();

        Callback::from(move |e: SubmitEvent| {
            e.prevent_default();

            // Validate
            if date_error.is_some() {
                return;
            }

            // Create snapshot
            let snapshot = PortfolioSnapshot::new(*date, (*entries).clone())
                .with_exchange_rates((*exchange_rates).clone());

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
        <form onsubmit={on_submit}>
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

                    // Exchange rates note
                    <div class="alert alert-info">
                        <small>
                            <i class="bi bi-info-circle"></i>
                            {" Note: Exchange rates will be fetched automatically when saving. For now, manual exchange rate entry is not yet implemented."}
                        </small>
                    </div>
                </div>

                // Form actions
                <div class="card-footer">
                    <div class="d-flex gap-2 justify-content-end">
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
                            disabled={date_error.is_some()}
                        >
                            {if is_editing { "Update Snapshot" } else { "Save Snapshot" }}
                        </button>
                    </div>
                </div>
            </div>
        </form>
    }
}
