use rust_decimal::Decimal;
use std::str::FromStr;
use web_sys::HtmlInputElement;
use yew::prelude::*;

#[derive(Properties, PartialEq)]
pub struct CurrencyInputProps {
    /// Current value as Decimal
    pub value: Option<Decimal>,
    /// Callback when a valid amount is entered or the amount is cleared
    pub on_change: Callback<Option<Decimal>>,
    /// Label for the input
    pub label: String,
    /// Optional placeholder text
    #[prop_or_default]
    pub placeholder: Option<String>,
    /// Whether the field is required
    #[prop_or(false)]
    pub required: bool,
    /// Whether the field is disabled
    #[prop_or(false)]
    pub disabled: bool,
    /// Minimum allowed value
    #[prop_or_else(|| Decimal::ZERO)]
    pub min: Decimal,
    /// Optional ID for the input element
    #[prop_or_default]
    pub id: Option<String>,
}

#[function_component(CurrencyInput)]
pub fn currency_input(props: &CurrencyInputProps) -> Html {
    let input_value = use_state(|| amount_text(props.value));
    let is_valid = use_state(|| true);

    // Sync input_value with props.value when it changes externally
    use_effect_with(props.value, {
        let input_value = input_value.clone();
        move |value| {
            input_value.set(amount_text(*value));
            || ()
        }
    });

    let on_input = {
        let input_value = input_value.clone();
        let is_valid = is_valid.clone();
        let on_change = props.on_change.clone();
        let min = props.min;

        Callback::from(move |e: InputEvent| {
            let input: HtmlInputElement = e.target_unchecked_into();
            let value = input.value();
            input_value.set(value.clone());

            // Try to parse as Decimal
            match Decimal::from_str(&value) {
                Ok(decimal) => {
                    if decimal >= min {
                        is_valid.set(true);
                        on_change.emit(Some(decimal));
                    } else {
                        is_valid.set(false);
                    }
                }
                Err(_) => {
                    // Allow empty string or partial input like "123."
                    if value.is_empty() {
                        is_valid.set(true);
                        on_change.emit(None);
                    } else if value.ends_with('.') || value == "-" {
                        is_valid.set(true);
                    } else {
                        is_valid.set(false);
                    }
                }
            }
        })
    };

    let on_blur = {
        let input_value = input_value.clone();
        let is_valid = is_valid.clone();
        let on_change = props.on_change.clone();
        let value = props.value;
        let min = props.min;

        Callback::from(move |_| {
            // On blur, validate and clean up the input
            match Decimal::from_str(&*input_value) {
                Ok(decimal) => {
                    if decimal >= min {
                        is_valid.set(true);
                        // Format the value properly
                        input_value.set(decimal.to_string());
                    } else {
                        // Reset to previous valid value
                        is_valid.set(true);
                        input_value.set(amount_text(value));
                    }
                }
                Err(_) => {
                    // Invalid input, reset to previous value
                    is_valid.set(true);
                    input_value.set(amount_text(value));
                    on_change.emit(value);
                }
            }
        })
    };

    let input_class = if *is_valid {
        "form-control"
    } else {
        "form-control is-invalid"
    };

    html! {
        <div class="mb-3">
            <label for={props.id.clone()} class="form-label">
                {&props.label}
                {if props.required { html! { <span class="text-danger">{" *"}</span> } } else { html! {} }}
            </label>
            <input
                type="text"
                class={input_class}
                id={props.id.clone()}
                value={(*input_value).clone()}
                placeholder={props.placeholder.clone()}
                required={props.required}
                disabled={props.disabled}
                oninput={on_input}
                onblur={on_blur}
                inputmode="decimal"
            />
            {if !*is_valid {
                html! {
                    <div class="invalid-feedback">
                        {format!("Please enter a valid number >= {}", props.min)}
                    </div>
                }
            } else {
                html! {}
            }}
        </div>
    }
}

fn amount_text(amount: Option<Decimal>) -> String {
    amount
        .map(|amount| amount.normalize().to_string())
        .unwrap_or_default()
}
