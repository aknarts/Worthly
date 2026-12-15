use rust_decimal::Decimal;
use web_sys::HtmlSelectElement;
use yew::prelude::*;

use super::CurrencyInput;
use crate::models::{Currency, PlatformEntry};

#[derive(Properties, PartialEq)]
pub struct PlatformEntryRowProps {
    /// Current platform entry data
    pub entry: PlatformEntry,
    /// Index of this entry in the list
    pub index: usize,
    /// Callback when entry is updated
    pub on_change: Callback<(usize, PlatformEntry)>,
    /// Callback when entry should be removed
    pub on_remove: Callback<usize>,
    /// Available platforms to choose from
    pub platforms: Vec<String>,
    /// Whether this row can be removed
    #[prop_or(true)]
    pub removable: bool,
}

#[function_component(PlatformEntryRow)]
pub fn platform_entry_row(props: &PlatformEntryRowProps) -> Html {
    let entry = props.entry.clone();
    let index = props.index;

    let on_platform_change = {
        let on_change = props.on_change.clone();
        let entry = entry.clone();
        Callback::from(move |e: Event| {
            let select: HtmlSelectElement = e.target_unchecked_into();
            let new_entry = PlatformEntry {
                platform: select.value(),
                ..entry.clone()
            };
            on_change.emit((index, new_entry));
        })
    };

    let on_currency_change = {
        let on_change = props.on_change.clone();
        let entry = entry.clone();
        Callback::from(move |e: Event| {
            let select: HtmlSelectElement = e.target_unchecked_into();
            let currency = Currency::from_code(&select.value());
            let new_entry = PlatformEntry {
                currency,
                ..entry.clone()
            };
            on_change.emit((index, new_entry));
        })
    };

    let on_invested_change = {
        let on_change = props.on_change.clone();
        let entry = entry.clone();
        Callback::from(move |value: Option<Decimal>| {
            let new_entry = PlatformEntry {
                invested_amount: value,
                ..entry.clone()
            };
            on_change.emit((index, new_entry));
        })
    };

    let on_current_value_change = {
        let on_change = props.on_change.clone();
        let entry = entry.clone();
        Callback::from(move |value: Option<Decimal>| {
            let new_entry = PlatformEntry {
                current_value_amount: value,
                ..entry.clone()
            };
            on_change.emit((index, new_entry));
        })
    };

    let on_remove_click = {
        let on_remove = props.on_remove.clone();
        Callback::from(move |_| {
            on_remove.emit(index);
        })
    };

    // Calculate gain/loss for preview
    let gain_loss_class = entry.profit_loss().map(|gain| {
        if gain >= Decimal::ZERO {
            "text-success"
        } else {
            "text-danger"
        }
    });
    let gain_loss_text = match (entry.profit_loss(), entry.profit_loss_percent()) {
        (Some(gain), Some(percent)) => {
            format!("{} {} ({:+.2}%)", gain, entry.currency.symbol(), percent)
        }
        _ => "Unavailable".to_owned(),
    };

    html! {
        <div class="card mb-3">
            <div class="card-body">
                <div class="row g-3 align-items-start">
                    // Platform selector
                    <div class="col-md-3">
                        <label class="form-label">
                            {"Platform"}
                            <span class="text-danger">{" *"}</span>
                        </label>
                        <select
                            class="form-select"
                            onchange={on_platform_change}
                            required={true}
                        >
                            <option value="" disabled={true} selected={entry.platform.is_empty()}>{"Select platform..."}</option>
                            {for props.platforms.iter().map(|platform| {
                                html! {
                                    <option value={platform.clone()} selected={*platform == entry.platform}>
                                        {platform}
                                    </option>
                                }
                            })}
                        </select>
                    </div>

                    // Currency selector
                    <div class="col-md-2">
                        <label class="form-label">
                            {"Currency"}
                            <span class="text-danger">{" *"}</span>
                        </label>
                        <select
                            class="form-select"
                            onchange={on_currency_change}
                            required={true}
                        >
                            {for Currency::all().into_iter().map(|currency| html! {
                                <option value={currency.code()} selected={currency == entry.currency}>{currency.code()}</option>
                            })}
                        </select>
                    </div>

                    // Invested amount
                    <div class="col-md-3">
                        <CurrencyInput
                            value={entry.invested_amount}
                            on_change={on_invested_change}
                            label="Invested"
                            placeholder="Unknown"
                            id={format!("invested-{index}")}
                            min={Decimal::ZERO}
                        />
                    </div>

                    // Current value
                    <div class="col-md-3">
                        <CurrencyInput
                            value={entry.current_value_amount}
                            on_change={on_current_value_change}
                            label="Current Value"
                            placeholder="Unknown"
                            id={format!("current-value-{index}")}
                            min={Decimal::ZERO}
                        />
                    </div>

                    // Remove button
                    <div class="col-md-1 d-flex align-items-end">
                        {if props.removable {
                            html! {
                                <button
                                    type="button"
                                    class="btn btn-outline-danger mb-3"
                                    onclick={on_remove_click}
                                    title="Remove platform"
                                >
                                    <i class="bi bi-trash"></i>
                                </button>
                            }
                        } else {
                            html! {}
                        }}
                    </div>
                </div>

                // Show gain/loss preview
                <div class="row">
                    <div class="col-12">
                        <small class="text-muted">
                            {"Gain/Loss: "}
                            <span class={classes!(gain_loss_class)}>
                                {gain_loss_text}
                            </span>
                        </small>
                    </div>
                </div>
            </div>
        </div>
    }
}
