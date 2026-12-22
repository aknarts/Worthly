use rust_decimal::Decimal;
use std::str::FromStr;
use web_sys::HtmlInputElement;
use yew::prelude::*;

#[derive(Properties, PartialEq)]
pub struct CurrencyInputProps {
    pub value: Option<Decimal>,
    pub on_change: Callback<Option<Decimal>>,
    pub label: String,
    #[prop_or_default]
    pub placeholder: Option<String>,
    #[prop_or_else(|| Decimal::ZERO)]
    pub min: Decimal,
    pub id: String,
}

#[function_component(CurrencyInput)]
pub fn currency_input(props: &CurrencyInputProps) -> Html {
    // The owning row has a stable key. Keep its draft even when another field changes.
    let draft = use_state(|| {
        props
            .value
            .map(|amount| amount.normalize().to_string())
            .unwrap_or_default()
    });
    let error = use_state(String::new);
    let error_id = format!("{}-error", props.id);
    let invalid = !error.is_empty();

    let on_input = {
        let draft = draft.clone();
        let error = error.clone();
        let on_change = props.on_change.clone();
        let min = props.min;
        Callback::from(move |event: InputEvent| {
            let input: HtmlInputElement = event.target_unchecked_into();
            let text = input.value();
            let value = text.trim();
            let message = if value.is_empty() {
                on_change.emit(None);
                String::new()
            } else {
                match Decimal::from_str(value) {
                    Ok(amount) if amount >= min => {
                        on_change.emit(Some(amount));
                        String::new()
                    }
                    Ok(_) => format!("Enter an amount of {min} or more."),
                    Err(_) => {
                        "Enter an amount using a decimal point, or leave it blank if unknown."
                            .to_owned()
                    }
                }
            };
            input.set_custom_validity(&message);
            error.set(message);
            draft.set(text);
        })
    };

    html! {
        <div>
            <label for={props.id.clone()} class="form-label">{&props.label}</label>
            <input
                type="text"
                class={classes!("form-control", invalid.then_some("is-invalid"))}
                id={props.id.clone()}
                value={(*draft).clone()}
                placeholder={props.placeholder.clone()}
                aria-invalid={invalid.then_some("true")}
                aria-describedby={invalid.then_some(error_id.clone())}
                oninput={on_input}
                inputmode="decimal"
            />
            if invalid {
                <div id={error_id} class="invalid-feedback">{&*error}</div>
            }
        </div>
    }
}
