use chrono::{Local, NaiveDate};
use rust_decimal::Decimal;
use wasm_bindgen_futures::spawn_local;
use web_sys::{FormData, HtmlFormElement, HtmlInputElement};
use yew::prelude::*;

use crate::{
    models::{
        earnings::{
            ContractorAssumptions, ContractorSettings, EarningsAmounts, EarningsEntry,
            EarningsRecord,
        },
        Currency,
    },
    services::backend,
};

#[derive(Properties, PartialEq)]
pub(super) struct EntryFormProps {
    pub original: Option<EarningsRecord>,
    pub currency: Currency,
    pub heading_ref: NodeRef,
    pub on_save: Callback<EarningsRecord>,
    pub on_cancel: Callback<()>,
    pub on_expired: Callback<()>,
}

#[function_component(EntryForm)]
pub(super) fn entry_form(props: &EntryFormProps) -> Html {
    let error = use_state(|| None::<String>);
    let busy = use_state(|| false);
    let previous = props.original.as_ref().map(|record| &record.entry);
    let amounts = previous
        .map(|entry| entry.amounts.clone())
        .unwrap_or_default();
    let month = previous
        .map(|entry| entry.period)
        .unwrap_or_else(|| Local::now().date_naive());
    let currency = previous.map_or(props.currency, |entry| entry.currency);
    let date = previous
        .and_then(|entry| entry.paid_on)
        .map(|date| date.to_string());
    let estimated = use_state(|| previous.is_some_and(|entry| entry.principal_estimated));
    let on_estimated = {
        let estimated = estimated.clone();
        Callback::from(move |event: Event| {
            estimated.set(event.target_unchecked_into::<HtmlInputElement>().checked());
        })
    };
    let onsubmit = {
        let error = error.clone();
        let busy = busy.clone();
        let on_save = props.on_save.clone();
        let on_expired = props.on_expired.clone();
        let original = props.original.clone();
        Callback::from(move |event: SubmitEvent| {
            event.prevent_default();
            if *busy {
                return;
            }
            let entry = match form_data(&event).and_then(|form| parse_entry(&form)) {
                Ok(entry) => entry,
                Err(message) => {
                    error.set(Some(message));
                    return;
                }
            };
            busy.set(true);
            error.set(None);
            let original = original.clone();
            let on_save = on_save.clone();
            let on_expired = on_expired.clone();
            let error = error.clone();
            let busy = busy.clone();
            spawn_local(async move {
                match backend::save_earnings(&entry, original.as_ref()).await {
                    Ok(record) => on_save.emit(record),
                    Err(failure) if failure.signed_out() => on_expired.emit(()),
                    Err(failure) => {
                        error.set(Some(failure.message));
                        busy.set(false);
                    }
                }
            });
        })
    };

    html! {
        <section class="card mb-4" aria-labelledby="earnings-entry-heading">
            <div class="card-body">
                <h2 class="h5" id="earnings-entry-heading" tabindex="-1" ref={props.heading_ref.clone()}>
                    {if props.original.is_some() { "Edit earnings month" } else { "Add earnings month" }}
                </h2>
                <p class="small text-body-secondary">{"Enter one total per month and currency. Leave unknown amounts blank and enter 0 when an amount is zero."}</p>
                {message(error.as_deref())}
                <form {onsubmit}>
                    <fieldset disabled={*busy} class="row g-3">
                        <Field name="period" label="Payroll month" kind="month"
                            initial={month.format("%Y-%m").to_string()} required={true} />
                        <div class="col-sm-6 col-lg-4">
                            <label for="earnings-currency" class="form-label">{"Currency"}</label>
                            <select class="form-select" name="currency" id="earnings-currency">
                                {for Currency::all().into_iter().map(|code| html! {
                                    <option selected={code == currency} value={code.code()}>{code.code()}</option>
                                })}
                            </select>
                        </div>
                        <Field name="paid_on" kind="date" label="Payment date" initial={date.unwrap_or_default()} />
                        {money("gross_pay", "Gross pay", amounts.gross_pay)}
                        {money("net_pay", "Net pay", amounts.net_pay)}
                        {money("bank_transfer", "Bank transfer", amounts.bank_transfer)}
                        {money("payable", "Total payable", amounts.payable)}
                        {money("bonus", "Bonus included in pay", amounts.bonus)}
                        {money("other_employer_benefits", "Other benefits outside gross pay", amounts.other_employer_benefits)}
                        <div class="col-12"><h3 class="h6 border-top pt-3 mb-0">{"Contributions and benefits"}</h3></div>
                        {money("espp_deduction", "ESPP deducted", amounts.espp_deduction)}
                        {money("espp_refund", "ESPP refunded", amounts.espp_refund)}
                        {money("espp_purchase_spend", "ESPP money used to buy shares", amounts.espp_purchase_spend)}
                        {money("espp_benefit", "ESPP benefit at purchase", amounts.espp_benefit)}
                        {money("employee_pension", "Employee pension", amounts.employee_pension)}
                        {money("employer_pension", "Employer pension", amounts.employer_pension)}
                        {money("investments", "Other investment contributions", amounts.investments)}
                        {money("mortgage_principal", "Mortgage principal", amounts.mortgage_principal)}
                        <div class="col-sm-6 col-lg-4 d-flex align-items-end pb-2">
                            <div class="form-check">
                                <input name="principal_estimated" id="principal-estimated"
                                    type="checkbox" class="form-check-input" checked={*estimated} onchange={on_estimated} />
                                <label for="principal-estimated" class="form-check-label">{"Principal is estimated"}</label>
                            </div>
                        </div>
                        {actions(*busy, props.on_cancel.clone(), "Save earnings")}
                    </fieldset>
                </form>
            </div>
        </section>
    }
}

#[derive(Properties, PartialEq)]
pub(super) struct SettingsFormProps {
    pub original: Option<ContractorSettings>,
    pub heading_ref: NodeRef,
    pub on_save: Callback<ContractorSettings>,
    pub on_cancel: Callback<()>,
    pub on_expired: Callback<()>,
}

#[function_component(SettingsForm)]
pub(super) fn settings_form(props: &SettingsFormProps) -> Html {
    let error = use_state(|| None::<String>);
    let busy = use_state(|| false);
    let current = props
        .original
        .as_ref()
        .map(|settings| &settings.assumptions);
    let onsubmit = {
        let error = error.clone();
        let busy = busy.clone();
        let on_save = props.on_save.clone();
        let on_expired = props.on_expired.clone();
        let revision = props
            .original
            .as_ref()
            .map(|settings| settings.revision.clone());
        Callback::from(move |event: SubmitEvent| {
            event.prevent_default();
            if *busy {
                return;
            }
            let assumptions = match form_data(&event).and_then(|form| parse_settings(&form)) {
                Ok(assumptions) => assumptions,
                Err(message) => {
                    error.set(Some(message));
                    return;
                }
            };
            busy.set(true);
            error.set(None);
            let revision = revision.clone();
            let on_save = on_save.clone();
            let on_expired = on_expired.clone();
            let error = error.clone();
            let busy = busy.clone();
            spawn_local(async move {
                match backend::save_contractor_settings(&assumptions, revision.as_deref()).await {
                    Ok(settings) => on_save.emit(settings),
                    Err(failure) if failure.signed_out() => on_expired.emit(()),
                    Err(failure) => {
                        error.set(Some(failure.message));
                        busy.set(false);
                    }
                }
            });
        })
    };

    html! {
        <section class="card mb-4" aria-labelledby="contractor-settings-heading">
            <div class="card-body">
                <h2 class="h5" id="contractor-settings-heading" tabindex="-1" ref={props.heading_ref.clone()}>
                    {"Contractor rate assumptions"}
                </h2>
                <p class="small text-body-secondary">{"Subtract holidays and planned leave from the annual weekday baseline. Count each day off once."}</p>
                {message(error.as_deref())}
                <form {onsubmit}>
                    <fieldset disabled={*busy} class="row g-3">
                        <Field name="weekdays" kind="number" label="Annual weekdays"
                            initial={current.map_or(260, |a| a.weekdays).to_string()} required={true} />
                        <Field name="holidays" kind="number" label="Weekday holidays"
                            initial={current.map(|a| a.holidays.to_string()).unwrap_or_default()} required={true} />
                        <Field name="time_off" kind="number" label="Other days off"
                            initial={current.map(|a| a.time_off.to_string()).unwrap_or_default()} required={true} />
                        {money("espp_discount_percent", "ESPP discount (%)", current.and_then(|a| a.espp_discount_percent))}
                        {actions(*busy, props.on_cancel.clone(), "Save assumptions")}
                    </fieldset>
                </form>
            </div>
        </section>
    }
}

#[derive(Properties, PartialEq)]
struct FieldProps {
    name: &'static str,
    label: &'static str,
    kind: &'static str,
    initial: String,
    #[prop_or_default]
    required: bool,
}

#[function_component(Field)]
fn field(props: &FieldProps) -> Html {
    let value = use_state(|| props.initial.clone());
    let oninput = {
        let value = value.clone();
        Callback::from(move |event: InputEvent| {
            value.set(event.target_unchecked_into::<HtmlInputElement>().value());
        })
    };
    let id = format!("earnings-field-{}", props.name);
    html! {
        <div class="col-sm-6 col-lg-4">
            <label for={id.clone()} class="form-label">{props.label}</label>
            <input id={id} name={props.name} type={props.kind} class="form-control"
                value={(*value).clone()} {oninput} required={props.required}
                min={(props.kind == "number").then_some("0")} max={(props.kind == "number").then_some("366")}
                pattern={(props.kind == "month").then_some("[0-9]{4}-[0-9]{2}")}
                inputmode={(props.kind == "text").then_some("decimal")}
                maxlength={(props.kind == "text").then_some("32")} autocomplete="off" />
        </div>
    }
}

fn money(name: &'static str, label: &'static str, value: Option<Decimal>) -> Html {
    html! {
        <Field {name} {label} kind="text" initial={value.map(|value| value.to_string()).unwrap_or_default()} />
    }
}

fn message(error: Option<&str>) -> Html {
    error
        .map(|text| html! { <p class="alert alert-danger" role="alert">{text}</p> })
        .unwrap_or_default()
}

fn actions(busy: bool, cancel: Callback<()>, label: &'static str) -> Html {
    html! {
        <div class="col-12 d-flex flex-wrap gap-2">
            <button type="submit" class="btn btn-primary">
                {if busy { "Saving…" } else { label }}
            </button>
            <button type="button" class="btn btn-outline-secondary" onclick={cancel.reform(|_| ())}>{"Cancel"}</button>
        </div>
    }
}

fn form_data(event: &SubmitEvent) -> Result<FormData, String> {
    event
        .target_dyn_into::<HtmlFormElement>()
        .and_then(|form| FormData::new_with_form(&form).ok())
        .ok_or_else(|| "Could not read the form.".into())
}

fn form_value(form: &FormData, name: &str) -> String {
    form.get(name)
        .as_string()
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn decimal(form: &FormData, field: &str, label: &str) -> Result<Option<Decimal>, String> {
    let value = form_value(form, field);
    if value.is_empty() {
        return Ok(None);
    }
    Decimal::from_str_exact(&value.replace(',', "."))
        .map(Some)
        .map_err(|_| format!("Enter a decimal number for {label}."))
}

fn parse_entry(form: &FormData) -> Result<EarningsEntry, String> {
    let month = form_value(form, "period");
    let period = NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d")
        .map_err(|_| "Enter a valid payroll month.".to_owned())?;
    let payment = form_value(form, "paid_on");
    let paid_on = (!payment.is_empty())
        .then(|| NaiveDate::parse_from_str(&payment, "%Y-%m-%d"))
        .transpose()
        .map_err(|_| "Enter a valid payment date.".to_owned())?;
    let currency = match form_value(form, "currency").as_str() {
        "CZK" => Currency::CZK,
        "EUR" => Currency::EUR,
        "USD" => Currency::USD,
        _ => return Err("Select a currency.".into()),
    };
    let entry = EarningsEntry {
        period,
        currency,
        paid_on,
        amounts: EarningsAmounts {
            gross_pay: decimal(form, "gross_pay", "gross pay")?,
            net_pay: decimal(form, "net_pay", "net pay")?,
            payable: decimal(form, "payable", "total payable")?,
            bank_transfer: decimal(form, "bank_transfer", "bank transfer")?,
            espp_deduction: decimal(form, "espp_deduction", "ESPP deducted")?,
            espp_refund: decimal(form, "espp_refund", "ESPP refunded")?,
            espp_purchase_spend: decimal(
                form,
                "espp_purchase_spend",
                "ESPP money used to buy shares",
            )?,
            espp_benefit: decimal(form, "espp_benefit", "ESPP benefit at purchase")?,
            employee_pension: decimal(form, "employee_pension", "employee pension")?,
            employer_pension: decimal(form, "employer_pension", "employer pension")?,
            investments: decimal(form, "investments", "investment contributions")?,
            mortgage_principal: decimal(form, "mortgage_principal", "mortgage principal")?,
            bonus: decimal(form, "bonus", "bonus")?,
            other_employer_benefits: decimal(
                form,
                "other_employer_benefits",
                "other employer benefits",
            )?,
        },
        principal_estimated: form.has("principal_estimated"),
    };
    entry.validate()?;
    Ok(entry)
}

fn parse_settings(form: &FormData) -> Result<ContractorAssumptions, String> {
    let days = |field, label| {
        form_value(form, field)
            .parse::<u16>()
            .map_err(|_| format!("Enter a whole number for {label}."))
    };
    let assumptions = ContractorAssumptions {
        weekdays: days("weekdays", "annual weekdays")?,
        holidays: days("holidays", "weekday holidays")?,
        time_off: days("time_off", "other days off")?,
        espp_discount_percent: decimal(form, "espp_discount_percent", "ESPP discount")?,
    };
    assumptions.validate()?;
    Ok(assumptions)
}
