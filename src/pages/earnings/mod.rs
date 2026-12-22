mod forms;
mod metrics;

use std::{cell::Cell, collections::BTreeSet, rc::Rc};

use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Element, HtmlElement, HtmlSelectElement};
use yew::prelude::*;
use yew_router::prelude::*;

use crate::{
    components::{
        charts::{EarningsChart, EarningsPoint},
        context::backend_context::BackendContext,
    },
    hooks::Theme,
    models::{
        earnings::{ContractorAssumptions, ContractorSettings, EarningsData, EarningsRecord},
        Currency,
    },
    routes::Route,
    services::backend,
    utils::{format_date_locale, DashboardStats},
};

use forms::{EntryForm, SettingsForm};
use metrics::{espp_benefit, months, net_espp, savings_rate, total_pension, Summary, Total};

#[function_component(Earnings)]
pub fn earnings() -> Html {
    let context = use_context::<BackendContext>();
    html! {
        <div class="container py-4">
            if let Some(context) = context {
                <ConnectedEarnings on_expired={context.on_expired} />
            } else {
                <h1>{"Earnings"}</h1>
                <p class="text-body-secondary">{"Sign in to track earnings."}</p>
            }
        </div>
    }
}

#[derive(Properties, PartialEq)]
struct ConnectedEarningsProps {
    on_expired: Callback<()>,
}

#[derive(Clone, PartialEq)]
enum Editor {
    Entry(Option<Box<EarningsRecord>>),
    Contractor,
}

#[function_component(ConnectedEarnings)]
fn connected_earnings(props: &ConnectedEarningsProps) -> Html {
    let data = use_earnings(props.on_expired.clone());
    let currency_choice = use_state(|| None::<Currency>);
    let year_choice = use_state(|| None::<i32>);
    let editor = use_state(|| None::<Editor>);
    let notice = use_state(|| None::<&'static str>);
    let form_heading = use_node_ref();
    let add_month = use_node_ref();
    let editor_trigger = use_mut_ref(|| None::<HtmlElement>);
    {
        let form_heading = form_heading.clone();
        let add_month = add_month.clone();
        let editor_trigger = editor_trigger.clone();
        use_effect_with(editor.is_some(), move |open| {
            let target = if *open {
                form_heading.cast::<HtmlElement>()
            } else {
                editor_trigger.borrow_mut().take().and_then(|trigger| {
                    if trigger.is_connected() {
                        Some(trigger)
                    } else {
                        add_month.cast::<HtmlElement>()
                    }
                })
            };
            if let Some(target) = target {
                let _ = target.focus();
            }
        });
    }

    let earnings = match data.as_ref() {
        Some(Ok(data)) => data,
        status => {
            return html! {
                <>
                    <h1>{"Earnings"}</h1>
                    {loading(status)}
                </>
            }
        }
    };
    let (currency, year, filters) = period_filters(
        &earnings.records,
        &currency_choice,
        &year_choice,
        "earnings-view",
        editor.is_some(),
    );
    let history = months(&earnings.records, currency, year);
    let assumptions = earnings
        .contractor
        .as_ref()
        .map(|settings| &settings.assumptions);
    let summary = Summary::calculate(
        history.iter().filter_map(|(_, record)| *record),
        assumptions,
    );
    let open_editor = {
        let editor = editor.clone();
        let notice = notice.clone();
        Callback::from(move |(new_editor, event): (Editor, MouseEvent)| {
            *editor_trigger.borrow_mut() = event
                .target_dyn_into::<Element>()
                .and_then(|target| target.closest("button").ok().flatten())
                .and_then(|button| button.dyn_into::<HtmlElement>().ok());
            notice.set(None);
            editor.set(Some(new_editor));
        })
    };
    let cancel = {
        let editor = editor.clone();
        Callback::from(move |_| editor.set(None))
    };

    let form = match editor.as_ref() {
        Some(Editor::Entry(original)) => {
            let on_save = {
                let data = data.clone();
                let records = earnings.records.clone();
                let contractor = earnings.contractor.clone();
                let currency_choice = currency_choice.clone();
                let year_choice = year_choice.clone();
                let cancel = cancel.clone();
                let notice = notice.clone();
                Callback::from(move |record: EarningsRecord| {
                    let mut updated = records.clone();
                    updated.retain(|row| row.id != record.id);
                    let currency = record.entry.currency;
                    let period = record.entry.period;
                    updated.push(record);
                    let visible = months(&updated, currency, year)
                        .iter()
                        .any(|(month, _)| *month == period);
                    currency_choice.set(Some(currency));
                    if !visible {
                        year_choice.set(Some(period.year()));
                    }
                    data.set(Some(Ok(EarningsData {
                        records: updated,
                        contractor: contractor.clone(),
                    })));
                    cancel.emit(());
                    notice.set(Some("Earnings saved."));
                })
            };
            let key = original
                .as_ref()
                .map(|row| row.id.clone())
                .unwrap_or_default();
            html! {
                <EntryForm {key} original={original.as_deref().cloned()} {currency} {on_save}
                    heading_ref={form_heading.clone()} on_cancel={cancel.clone()} on_expired={props.on_expired.clone()} />
            }
        }
        Some(Editor::Contractor) => {
            let on_save = {
                let data = data.clone();
                let records = earnings.records.clone();
                let cancel = cancel.clone();
                let notice = notice.clone();
                Callback::from(move |settings: ContractorSettings| {
                    data.set(Some(Ok(EarningsData {
                        records: records.clone(),
                        contractor: Some(settings),
                    })));
                    cancel.emit(());
                    notice.set(Some("Contractor assumptions saved."));
                })
            };
            html! {
                <SettingsForm original={earnings.contractor.clone()} {on_save}
                    heading_ref={form_heading.clone()} on_cancel={cancel.clone()} on_expired={props.on_expired.clone()} />
            }
        }
        None => Html::default(),
    };

    html! {
        <>
            <header class="d-flex justify-content-between align-items-center gap-3 flex-wrap mb-4">
                <h1 class="mb-0">{"Earnings"}</h1>
                <div class="d-flex gap-2 flex-wrap">
                    <button class="btn btn-outline-secondary" type="button" disabled={editor.is_some()}
                        onclick={open_editor.reform(|event| (Editor::Contractor, event))}>{"Contractor assumptions"}</button>
                    <button class="btn btn-primary" type="button" disabled={editor.is_some()} ref={add_month}
                        onclick={open_editor.reform(|event| (Editor::Entry(None), event))}>{"Add month"}</button>
                </div>
            </header>
            if let Some(message) = *notice {
                <p class="alert alert-success" role="status">{message}</p>
            }
            {form}
            {filters}
            if summary.months == 0 {
                <p class="text-body-secondary">{format!("No earnings recorded in {currency}.")}</p>
            } else {
                {period_summary(&history, &summary, currency, assumptions)}
                <section>
                    <h2 class="h5" id="earnings-history">{"Monthly history"}</h2>
                    <div class="table-responsive position-relative" tabindex="0" role="region"
                        aria-labelledby="earnings-history">
                        <table class="table table-sm align-middle">
                            <thead><tr>
                                <th scope="col">{"Month"}</th>
                                {for [
                                    ("Gross pay", true), ("Net pay", false), ("Bank transfer", true),
                                    ("Net ESPP", true), ("Pension", true), ("Investments", true),
                                    ("Mortgage principal", true), ("Savings rate", false),
                                ].into_iter().map(|(label, desktop)| html! {
                                    <th class={classes!("text-end", desktop.then_some("d-none d-lg-table-cell"))} scope="col">{label}</th>
                                })}
                                <th scope="col"><span class="visually-hidden">{"Actions"}</span></th>
                            </tr></thead>
                            <tbody>
                                {for history.iter().rev().filter_map(|(_, record)| *record)
                                    .map(|record| history_row(record, assumptions, editor.is_some(), &open_editor))}
                            </tbody>
                        </table>
                    </div>
                    <p class="small text-body-secondary">{"Savings rate uses net pay and includes net ESPP, both pension contributions, and other investments. A dash indicates missing data."}</p>
                </section>
            }
        </>
    }
}

#[derive(Properties, PartialEq)]
pub struct DashboardEarningsProps {
    pub on_expired: Callback<()>,
    pub theme: Theme,
}

#[function_component(DashboardEarnings)]
pub fn dashboard_earnings(props: &DashboardEarningsProps) -> Html {
    let result = use_earnings(props.on_expired.clone());
    let currency_choice = use_state(|| None::<Currency>);
    let year_choice = use_state(|| None::<i32>);
    html! {
        <section class="mb-4" aria-labelledby="dashboard-earnings">
            <div class="d-flex flex-wrap justify-content-between align-items-center gap-2 mb-2">
                <h2 id="dashboard-earnings" class="h4 mb-0">{"Earnings"}</h2>
                <Link<Route> to={Route::Earnings} classes="btn btn-sm btn-outline-secondary">{"View earnings"}</Link<Route>>
            </div>
            {match result.as_ref() {
                Some(Ok(earnings)) if earnings.records.is_empty() => html! {
                    <p class="text-body-secondary">{"Add a payroll month to see average pay, savings and your contractor rate."}</p>
                },
                Some(Ok(earnings)) => {
                    let (currency, year, filters) = period_filters(
                        &earnings.records, &currency_choice, &year_choice, "dashboard-pay", false,
                    );
                    let history = months(&earnings.records, currency, year);
                    let assumptions = earnings.contractor.as_ref().map(|settings| &settings.assumptions);
                    let summary = Summary::calculate(history.iter().filter_map(|(_, record)| *record), assumptions);
                    let latest = history.iter().rev().find_map(|(month, record)| {
                        record.and_then(|row| row.entry.amounts.net_pay).map(|value| (*month, value))
                    });
                    let points: Vec<_> = history.iter().map(|(month, record)| EarningsPoint {
                        month: month.format("%b %y").to_string(),
                        net: record.and_then(|row| row.entry.amounts.net_pay),
                        transfer: record.and_then(|row| row.entry.amounts.bank_transfer),
                    }).collect();
                    html! {
                        <>
                            {filters}
                            if summary.months == 0 {
                                <p class="text-body-secondary">{format!("No earnings recorded in {currency}.")}</p>
                            } else {
                                <dl class="dashboard-summary earnings-summary border-top border-bottom mb-2">
                                    {metric("Latest net pay", amount(latest.map(|(_, value)| value), currency),
                                        latest.map(|(month, _)| month_label(month)).unwrap_or_default())}
                                    {metric("Average monthly net pay", amount(summary.net.average(), currency),
                                        observations(summary.net.count))}
                                    {metric("Average savings rate", percent(summary.savings.average()), observations(summary.savings.count()))}
                                    {contractor_metric(&summary, assumptions, currency)}
                                </dl>
                                <p class="small text-body-secondary mb-3">{coverage(&history, summary.months)}</p>
                                if points.iter().any(|point| point.net.is_some() || point.transfer.is_some()) {
                                    <EarningsChart {currency} theme={props.theme} {points} />
                                }
                            }
                        </>
                    }
                }
                status => loading(status),
            }}
        </section>
    }
}

fn period_filters(
    records: &[EarningsRecord],
    currency_choice: &UseStateHandle<Option<Currency>>,
    year_choice: &UseStateHandle<Option<i32>>,
    id_prefix: &str,
    disabled: bool,
) -> (Currency, Option<i32>, Html) {
    let currency = currency_choice.unwrap_or_else(|| default_currency(records));
    let years: BTreeSet<_> = records
        .iter()
        .filter(|record| record.entry.currency == currency)
        .map(|record| record.entry.period.year())
        .collect();
    let year = year_choice.filter(|year| years.contains(year));
    let on_currency = {
        let currency_choice = currency_choice.clone();
        let year_choice = year_choice.clone();
        Callback::from(move |event: Event| {
            let code = event.target_unchecked_into::<HtmlSelectElement>().value();
            currency_choice.set(Some(Currency::from_code(&code)));
            year_choice.set(None);
        })
    };
    let on_year = {
        let year_choice = year_choice.clone();
        Callback::from(move |event: Event| {
            year_choice.set(
                event
                    .target_unchecked_into::<HtmlSelectElement>()
                    .value()
                    .parse()
                    .ok(),
            );
        })
    };
    let currency_id = format!("{id_prefix}-currency");
    let period_id = format!("{id_prefix}-period");
    let filters = html! {
        <div class="d-flex gap-3 flex-wrap mb-3">
            <div>
                <label class="form-label small" for={currency_id.clone()}>{"Currency"}</label>
                <select class="form-select" id={currency_id} onchange={on_currency} {disabled}>
                    {for Currency::all().into_iter().map(|option| html! {
                        <option value={option.code()} selected={option == currency}>{option.code()}</option>
                    })}
                </select>
            </div>
            <div>
                <label class="form-label small" for={period_id.clone()}>{"Period"}</label>
                <select class="form-select" id={period_id} onchange={on_year} {disabled}>
                    <option value="" selected={year.is_none()}>{"Latest 12 months"}</option>
                    {for years.iter().rev().map(|option| html! {
                        <option value={option.to_string()} selected={year == Some(*option)}>{option}</option>
                    })}
                </select>
            </div>
        </div>
    };
    (currency, year, filters)
}

#[hook]
fn use_earnings(on_expired: Callback<()>) -> UseStateHandle<Option<Result<EarningsData, String>>> {
    let data = use_state(|| None::<Result<EarningsData, String>>);
    {
        let data = data.clone();
        use_effect_with(on_expired, move |on_expired| {
            let active = Rc::new(Cell::new(true));
            let pending = active.clone();
            let on_expired = on_expired.clone();
            spawn_local(async move {
                let response = backend::load_earnings().await;
                if pending.get() {
                    match response {
                        Ok(response) => data.set(Some(Ok(response))),
                        Err(error) if error.signed_out() => on_expired.emit(()),
                        Err(error) => data.set(Some(Err(error.message))),
                    }
                }
            });
            move || active.set(false)
        });
    }
    data
}

fn loading(status: Option<&Result<EarningsData, String>>) -> Html {
    match status {
        Some(Err(message)) => html! { <p class="alert alert-warning" role="alert">{message}</p> },
        _ => html! { <p class="text-body-secondary" role="status">{"Loading earnings…"}</p> },
    }
}

fn default_currency(records: &[EarningsRecord]) -> Currency {
    if records
        .iter()
        .any(|record| record.entry.currency == Currency::CZK)
    {
        Currency::CZK
    } else {
        records
            .iter()
            .max_by_key(|record| record.entry.period)
            .map_or(Currency::CZK, |record| record.entry.currency)
    }
}

fn period_summary(
    history: &[(NaiveDate, Option<&EarningsRecord>)],
    summary: &Summary,
    currency: Currency,
    assumptions: Option<&ContractorAssumptions>,
) -> Html {
    let savings = |with_principal| {
        let (label, rates) = if with_principal {
            (
                "Savings rate with mortgage principal",
                &summary.savings_with_principal,
            )
        } else {
            ("Savings rate", &summary.savings)
        };
        let estimate = if with_principal && summary.uses_estimated_principal {
            " · includes estimates"
        } else {
            ""
        };
        metric(
            label,
            percent(rates.average()),
            format!(
                "Median {} · {}{estimate}",
                percent(rates.median()),
                observations(rates.count())
            ),
        )
    };
    html! {
        <section class="mb-4" aria-label="Period summary">
            <p class="small text-body-secondary mb-2">{coverage(history, summary.months)}</p>
            <dl class="dashboard-summary earnings-summary border-top border-bottom mb-0">
                {average("Average monthly gross pay", &summary.gross, currency)}
                {average("Average monthly net pay", &summary.net, currency)}
                {average("Average net ESPP", &summary.espp, currency)}
                {average("Average pension", &summary.pension, currency)}
                {savings(false)}
                {savings(true)}
                {contractor_metric(summary, assumptions, currency)}
            </dl>
        </section>
    }
}

fn coverage(history: &[(NaiveDate, Option<&EarningsRecord>)], recorded: usize) -> String {
    match (history.first(), history.last()) {
        (Some((first, _)), Some((last, _))) => format!(
            "{} – {} · {recorded} of {} months recorded",
            month_label(*first),
            month_label(*last),
            history.len()
        ),
        _ => String::new(),
    }
}

fn average(label: &str, total: &Total, currency: Currency) -> Html {
    let detail = total
        .value()
        .map(|value| {
            format!(
                "{} · {} total",
                observations(total.count),
                amount(Some(value), currency)
            )
        })
        .unwrap_or_else(|| observations(0));
    metric(label, amount(total.average(), currency), detail)
}

fn contractor_metric(
    summary: &Summary,
    assumptions: Option<&ContractorAssumptions>,
    currency: Currency,
) -> Html {
    let rate = assumptions.and_then(|settings| summary.daily_rate(settings));
    let detail = match (
        rate,
        assumptions.and_then(ContractorAssumptions::billable_days),
    ) {
        (Some(_), Some(days)) => {
            let mut detail = format!(
                "{days} billable days · {} annualized",
                observations(summary.compensation.count)
            );
            if summary.incomplete_benefit_months > 0 {
                detail.push_str(&format!(
                    " · benefits incomplete in {}",
                    observations(summary.incomplete_benefit_months)
                ));
            }
            if summary.estimated_espp_months > 0 {
                detail.push_str(" · includes estimated ESPP");
            }
            detail
        }
        _ if assumptions.is_none() => "Set contractor assumptions to calculate".into(),
        _ => "Enter gross pay to calculate".into(),
    };
    metric(
        "Pre-tax contractor day rate",
        amount(rate, currency),
        detail,
    )
}

fn metric(label: &str, value: String, detail: String) -> Html {
    html! {
        <div>
            <dt class="text-body-secondary fw-medium">{label}</dt>
            <dd class="dashboard-metric mb-1">{value}</dd>
            <dd class="small text-body-secondary mb-0">{detail}</dd>
        </div>
    }
}

fn observations(count: usize) -> String {
    format!("{count} {}", if count == 1 { "month" } else { "months" })
}

fn month_label(month: NaiveDate) -> String {
    month.format("%b %Y").to_string()
}

fn amount(value: Option<Decimal>, currency: Currency) -> String {
    value
        .map(|value| {
            format!(
                "{} {}",
                DashboardStats::format_decimal(value.round_dp(2)),
                currency
            )
        })
        .unwrap_or_else(|| "—".into())
}

fn percent(value: Option<Decimal>) -> String {
    value
        .and_then(|value| value.checked_mul(Decimal::ONE_HUNDRED))
        .map(|percent| format!("{}%", DashboardStats::format_decimal(percent.round_dp(2))))
        .unwrap_or_else(|| "—".into())
}

fn history_row(
    record: &EarningsRecord,
    assumptions: Option<&ContractorAssumptions>,
    editing: bool,
    open_editor: &Callback<(Editor, MouseEvent)>,
) -> Html {
    let entry = &record.entry;
    let a = &entry.amounts;
    let currency = entry.currency;
    let edit = {
        let record = Box::new(record.clone());
        open_editor.reform(move |event| (Editor::Entry(Some(record.clone())), event))
    };
    let month = month_label(entry.period);
    let (benefit, estimated) = espp_benefit(a, assumptions);
    let payment = entry
        .paid_on
        .map(format_date_locale)
        .unwrap_or_else(|| "—".into());
    html! {
        <tr key={record.id.clone()}>
            <th scope="row">
                <details>
                    <summary class="text-nowrap">{month.clone()}</summary>
                    <dl class="small fw-normal mt-2 mb-0">
                        <dt>{"Payment date"}</dt><dd>{payment}</dd>
                        {for [
                            ("Gross pay", a.gross_pay),
                            ("Bank transfer", a.bank_transfer),
                            ("Net ESPP", net_espp(a)),
                            ("Investments", a.investments),
                            (if entry.principal_estimated { "Mortgage principal (estimated)" } else { "Mortgage principal" },
                                a.mortgage_principal),
                        ].into_iter().map(|(label, value)| html! {
                            <><dt class="d-lg-none">{label}</dt><dd class="d-lg-none">{amount(value, currency)}</dd></>
                        })}
                        {for [
                            ("Total payable", a.payable),
                            ("Bonus included in pay", a.bonus),
                            ("ESPP deducted", a.espp_deduction),
                            ("ESPP refunded", a.espp_refund),
                            ("ESPP money used to buy shares", a.espp_purchase_spend),
                            (if estimated { "ESPP benefit (estimated)" } else { "ESPP benefit" }, benefit),
                            ("Employee pension", a.employee_pension),
                            ("Employer pension", a.employer_pension),
                            ("Other benefits outside gross pay", a.other_employer_benefits),
                        ].into_iter().map(|(label, value)| html! {
                            <><dt>{label}</dt><dd>{amount(value, currency)}</dd></>
                        })}
                        <dt>{"Savings with mortgage principal"}</dt>
                        <dd>{percent(savings_rate(a, true))}</dd>
                    </dl>
                </details>
            </th>
            {for [(a.gross_pay, true), (a.net_pay, false), (a.bank_transfer, true), (net_espp(a), true),
                (total_pension(a), true), (a.investments, true)].into_iter().map(|(value, desktop)| html! {
                    <td class={classes!("text-end", "text-nowrap", desktop.then_some("d-none d-lg-table-cell"))}>
                        {amount(value, currency)}
                    </td>
                })}
            <td class="text-end text-nowrap d-none d-lg-table-cell">
                {amount(a.mortgage_principal, currency)}
                if entry.principal_estimated {
                    <small class="d-block text-body-secondary">{"Estimated"}</small>
                }
            </td>
            <td class="text-end text-nowrap">{percent(savings_rate(a, false))}</td>
            <td class="text-end">
                <button class="btn btn-sm btn-outline-secondary" type="button" onclick={edit}
                    disabled={editing} aria-label={format!("Edit {month}")}>{"Edit"}</button>
            </td>
        </tr>
    }
}
