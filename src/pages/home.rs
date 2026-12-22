use std::{cell::Cell, rc::Rc};

use chrono::NaiveDate;
use rust_decimal::Decimal;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlSelectElement;
use yew::prelude::*;
use yew_router::prelude::*;

use crate::{
    components::{
        charts::{AllocationChart, ChartRecovery, NetWorthChart},
        context::backend_context::BackendContext,
        use_portfolio_context,
    },
    hooks::Theme,
    models::{compare_platforms, CashFlowPeriod, Currency, PlatformComparison, StoredSnapshot},
    routes::Route,
    services::backend,
    utils::{format_compact_date_locale, format_date_locale, DashboardStats},
};

use super::dividend_charts::DividendCharts;
use super::earnings::DashboardEarnings;

#[derive(Properties, PartialEq)]
pub struct HomeProps {
    pub theme: Theme,
    pub currency: Currency,
    pub on_currency_change: Callback<Currency>,
}

#[function_component(Home)]
pub fn home(props: &HomeProps) -> Html {
    let portfolio = use_portfolio_context();
    let on_expired = use_context::<BackendContext>().map(|context| context.on_expired);
    let snapshots = portfolio.handle.snapshots();
    let currency = props.currency;
    let on_currency_change = props.on_currency_change.reform(|event: Event| {
        Currency::from_code(&event.target_unchecked_into::<HtmlSelectElement>().value())
    });
    let dividends_anchor = use_node_ref();
    let jump_to_dividends =
        use_location().is_some_and(|location| location.hash() == "#dividend-charts");
    {
        let anchor = dividends_anchor.clone();
        use_effect_with(jump_to_dividends, move |jump| {
            if *jump {
                if let Some(element) = anchor.cast::<web_sys::Element>() {
                    element.scroll_into_view();
                }
            }
        });
    }

    html! {
        <div class="container py-4">
            <div class="d-flex flex-wrap justify-content-between align-items-center gap-2 mb-4">
                <h1 class="mb-0">{"Dashboard"}</h1>
                <div class="d-flex flex-wrap align-items-center gap-2">
                    <label class="form-label mb-0" for="primary-currency">{"Primary currency"}</label>
                    <select class="form-select w-auto" id="primary-currency" onchange={on_currency_change}>
                        {for Currency::all().into_iter().map(|option| html! {
                            <option value={option.code()} selected={option == currency}>{option.code()}</option>
                        })}
                    </select>
                    <Link<Route> to={Route::Add} classes="btn btn-primary">{"Add snapshot"}</Link<Route>>
                </div>
            </div>
            if let Some(error) = &portfolio.handle.error {
                <p class="alert alert-danger" role="alert">{error}</p>
            }
            <ChartRecovery />
            if let Some(latest) = snapshots.first() {
                <SnapshotComparison snapshots={snapshots.iter().map(|stored| (*stored).clone()).collect::<Vec<_>>()}
                    {currency} on_expired={on_expired.clone()} />
                <div class="row g-3 mb-4">
                    <div class="col-lg-8">
                        <section class="card h-100">
                            <div class="card-body">
                                <h2 class="h5">{"Net worth over time"}</h2>
                                <NetWorthChart
                                    snapshots={snapshots.iter().map(|stored| (*stored).clone()).collect::<Vec<_>>()}
                                    {currency} theme={props.theme}
                                />
                            </div>
                        </section>
                    </div>
                    <div class="col-lg-4">
                        <section class="card h-100">
                            <div class="card-body">
                                <h2 class="h5">{"Latest platform allocation"}</h2>
                                if latest.snapshot.total_value_in_currency(currency).is_some() {
                                    <AllocationChart snapshot={latest.snapshot.clone()} {currency} theme={props.theme} />
                                } else {
                                    <p class="text-body-secondary">
                                        {"Allocation needs a value and exchange rate for every platform."}
                                    </p>
                                }
                            </div>
                        </section>
                    </div>
                </div>
            } else {
                <p class="text-body-secondary">{"Save a snapshot to see your portfolio value and history."}</p>
            }
            if let Some(on_expired) = on_expired {
                <DashboardEarnings on_expired={on_expired.clone()} theme={props.theme} />
                <section id="dividend-charts" ref={dividends_anchor} aria-label="Dividend charts">
                    <div class="d-flex justify-content-end mb-2">
                        <Link<Route> to={Route::Dividends} classes="btn btn-sm btn-outline-secondary">
                            {"View dividend ledger"}
                        </Link<Route>>
                    </div>
                    <DividendCharts {on_expired} theme={props.theme} />
                </section>
            }
        </div>
    }
}

#[derive(Properties, PartialEq)]
struct ComparisonProps {
    snapshots: Vec<StoredSnapshot>,
    currency: Currency,
    on_expired: Option<Callback<()>>,
}

#[function_component(SnapshotComparison)]
fn snapshot_comparison(props: &ComparisonProps) -> Html {
    let selected_opening = use_state(|| None::<NaiveDate>);
    let selected_closing = use_state(|| None::<NaiveDate>);
    let order = use_state(|| String::from("contribution"));
    let currency = props.currency;
    let closing = props
        .snapshots
        .iter()
        .find(|stored| Some(stored.snapshot.date) == *selected_closing)
        .unwrap_or(&props.snapshots[0]);
    let earlier = props
        .snapshots
        .iter()
        .filter(|stored| stored.snapshot.date < closing.snapshot.date);
    let opening = earlier
        .clone()
        .find(|stored| Some(stored.snapshot.date) == *selected_opening)
        .or_else(|| earlier.clone().next());
    let dates = opening.map(|stored| (stored.snapshot.date, closing.snapshot.date));
    let cash_flows = use_cash_flows(dates, props.on_expired.clone());
    let response = cash_flows.as_deref();
    let period = response.and_then(|result| result.as_ref().ok());
    let mut rows = opening
        .map(|stored| compare_platforms(&stored.snapshot, &closing.snapshot, period, currency))
        .unwrap_or_default();
    let sort_amount = |row: &PlatformComparison<'_>| match order.as_str() {
        "relative" => row.change_percent,
        "adjusted" => row.adjusted_percent,
        _ => row.change,
    };
    rows.sort_by(|left, right| {
        sort_amount(right)
            .cmp(&sort_amount(left))
            .then_with(|| left.platform.cmp(right.platform))
    });

    let snapshot = &closing.snapshot;
    let stats =
        opening.map(|opening| DashboardStats::calculate(snapshot, &opening.snapshot, currency));
    let closing_value = snapshot.total_value_in_currency(currency);
    let gain = snapshot.total_profit_loss_in_currency(currency);
    let show_cash_flows = props.on_expired.is_some();
    let opening_changed = {
        let selection = selected_opening.clone();
        Callback::from(move |event: Event| selection.set(selected_date(event)))
    };
    let closing_changed =
        Callback::from(move |event: Event| selected_closing.set(selected_date(event)));
    let order_changed = {
        let order = order.clone();
        Callback::from(move |event: Event| {
            order.set(event.target_unchecked_into::<HtmlSelectElement>().value());
        })
    };

    html! {
        <section class="mb-4" aria-labelledby="snapshot-comparison">
            <div class="d-flex flex-wrap align-items-end justify-content-between gap-3 mb-3">
                <h2 id="snapshot-comparison" class="h4 mb-0">{"Snapshot comparison"}</h2>
                if props.snapshots.len() > 1 {
                    <div class="dashboard-dates">
                        <div>
                            <label for="opening-snapshot" class="form-label small mb-1">{"Opening snapshot"}</label>
                            <select id="opening-snapshot" class="form-select" onchange={opening_changed}
                                disabled={opening.is_none()}>
                                if opening.is_none() {
                                    <option selected={true}>{"No earlier snapshot"}</option>
                                }
                                {for earlier.map(|stored| date_option(stored, opening))}
                            </select>
                        </div>
                        <div>
                            <label for="closing-snapshot" class="form-label small mb-1">{"Closing snapshot"}</label>
                            <select id="closing-snapshot" class="form-select" onchange={closing_changed}>
                                {for props.snapshots.iter().take(props.snapshots.len() - 1)
                                    .map(|stored| date_option(stored, Some(closing)))}
                            </select>
                        </div>
                    </div>
                }
            </div>
            <dl class="dashboard-summary snapshot-summary mb-4 border-top border-bottom">
                <div>
                    <dt class="text-body-secondary fw-medium">{format!("Closing net worth ({currency})")}</dt>
                    <dd class="dashboard-metric mb-1">{amount(closing_value)}</dd>
                    <dd class="small mb-0">
                        <span class="d-flex flex-wrap column-gap-3">
                            {for Currency::all().into_iter().filter(|&other| other != currency).map(|other| {
                                let value = snapshot.total_value_in_currency(other);
                                html! { <span>{format!("{} {other}", amount(value))}</span> }
                            })}
                        </span>
                        <span class="d-block text-body-secondary">{format_date_locale(snapshot.date)}</span>
                    </dd>
                </div>
                <div>
                    <dt class="text-body-secondary fw-medium">{format!("Change in net worth ({currency})")}</dt>
                    <dd class={classes!("dashboard-metric", "mb-1", change_class(stats.as_ref().and_then(|s| s.monthly_change)))}>
                        {signed_amount(stats.as_ref().and_then(|s| s.monthly_change))}
                    </dd>
                    <dd class="small text-body-secondary mb-0">
                        {percent(stats.as_ref().and_then(|s| s.monthly_change_percent))}
                    </dd>
                </div>
                <div>
                    <dt class="text-body-secondary fw-medium">{format!("Closing value above invested ({currency})")}</dt>
                    <dd class={classes!("dashboard-metric", "mb-1", change_class(gain))}>{signed_amount(gain)}</dd>
                    <dd class="small text-body-secondary mb-0">
                        {percent(snapshot.total_profit_loss_percent(currency))}
                    </dd>
                </div>
            </dl>
            if opening.is_some() {
                <div class="d-flex flex-wrap justify-content-between align-items-end gap-2 mb-2">
                    <h3 class="h5 mb-0">{"Change by platform"}</h3>
                    <div class="dashboard-sort d-flex flex-wrap align-items-center gap-2">
                        <label for="platform-order" class="small text-nowrap">{"Sort by"}</label>
                        <select id="platform-order" class="form-select form-select-sm w-auto mw-100" onchange={order_changed}>
                            <option value="contribution" selected={order.as_str() == "contribution"}>{"Contribution"}</option>
                            <option value="relative" selected={order.as_str() == "relative"}>{"Balance change %"}</option>
                            if show_cash_flows {
                                <option value="adjusted" selected={order.as_str() == "adjusted"}>{"Adjusted change %"}</option>
                            }
                        </select>
                    </div>
                </div>
                <p class="small text-body-secondary mb-2 d-xl-none">{"Scroll sideways for more columns."}</p>
                <div class="table-responsive dashboard-comparison" tabindex="0" role="region" aria-label="Platform changes">
                    <table class="table table-hover align-middle mb-0">
                        <thead>
                            <tr>
                                <th scope="col">{"Platform"}</th>
                                <th scope="col" class="text-end">{format!("Opening {currency}")}</th>
                                <th scope="col" class="text-end">{format!("Closing {currency}")}</th>
                                <th scope="col" class="text-end">{format!("Contribution {currency}")}</th>
                                <th scope="col" class="text-end">{"Balance change %"}</th>
                                <th scope="col" class="text-end">{format!("FX effect {currency}")}</th>
                                if show_cash_flows {
                                    <th scope="col" class="text-end">{format!("Net cash flows {currency}")}</th>
                                    <th scope="col" class="text-end">{format!("Adjusted change {currency}")}</th>
                                    <th scope="col" class="text-end">{"Adjusted change %"}</th>
                                }
                            </tr>
                        </thead>
                        <tbody>{for rows.iter().map(|row| comparison_row(row, show_cash_flows))}</tbody>
                    </table>
                </div>
                <p class="dashboard-methodology small text-body-secondary mt-2 mb-2">
                    {format!("Contribution is the change in each platform’s {currency} balance. Entries present on one date affect the total through snapshot coverage.")}
                    if show_cash_flows {
                        {" Adjusted change removes FX and recorded cash flows, requires invested amounts to reconcile, and uses opening value for the percentage. Cash flows use closing exchange rates."}
                    }
                </p>
                if show_cash_flows {
                    {match response {
                        Some(Ok(period)) => cash_flow_details(period),
                        Some(Err(message)) => html! { <p class="alert alert-warning" role="alert">{message}</p> },
                        None => html! { <p class="small text-body-secondary" role="status">{"Loading cash flows…"}</p> },
                    }}
                }
            } else {
                <p class="text-body-secondary">{"Save a second snapshot to compare platform changes."}</p>
            }
            {closing_holdings(closing, currency)}
        </section>
    }
}

#[hook]
fn use_cash_flows(
    dates: Option<(NaiveDate, NaiveDate)>,
    on_expired: Option<Callback<()>>,
) -> Option<Rc<Result<CashFlowPeriod, String>>> {
    let result = use_state(|| None);
    {
        let result = result.clone();
        use_effect_with((dates, on_expired), move |(dates, on_expired)| {
            let cancelled = Rc::new(Cell::new(false));
            if let (Some((from, before)), Some(on_expired)) = (*dates, on_expired.clone()) {
                let cancelled = cancelled.clone();
                spawn_local(async move {
                    let response =
                        backend::load_cash_flows(&from.to_string(), &before.to_string()).await;
                    if cancelled.get() {
                        return;
                    }
                    match response {
                        Ok(period) => result.set(Some(((from, before), Rc::new(Ok(period))))),
                        Err(error) if error.signed_out() => on_expired.emit(()),
                        Err(error) => {
                            result.set(Some(((from, before), Rc::new(Err(error.message)))))
                        }
                    }
                });
            }
            move || cancelled.set(true)
        });
    }
    result
        .as_ref()
        .filter(|(range, _)| Some(*range) == dates)
        .map(|(_, response)| Rc::clone(response))
}

fn selected_date(event: Event) -> Option<NaiveDate> {
    event
        .target_unchecked_into::<HtmlSelectElement>()
        .value()
        .parse()
        .ok()
}

fn date_option(stored: &StoredSnapshot, selected: Option<&StoredSnapshot>) -> Html {
    let date = stored.snapshot.date;
    html! {
        <option value={date.to_string()} selected={selected.is_some_and(|selected| selected.id == stored.id)}>
            {format_compact_date_locale(date)}
        </option>
    }
}

fn comparison_row(row: &PlatformComparison<'_>, show_cash_flows: bool) -> Html {
    html! {
        <tr key={row.platform.to_owned()}>
            <th scope="row">
                <bdi>{row.platform}</bdi>
                if !row.coverage.is_empty() {
                    <small class="d-block fw-normal text-body-secondary">{row.coverage}</small>
                }
            </th>
            <td class="amount">{amount(row.opening)}</td>
            <td class="amount">{amount(row.closing)}</td>
            {change_cell(row.change, signed_amount)}
            {change_cell(row.change_percent, percent)}
            {change_cell(row.fx, signed_amount)}
            if show_cash_flows {
                <td class="amount">{signed_amount(row.cash_flow)}</td>
                {change_cell(row.adjusted, signed_amount)}
                {change_cell(row.adjusted_percent, percent)}
            }
        </tr>
    }
}

fn closing_holdings(closing: &StoredSnapshot, currency: Currency) -> Html {
    let snapshot = &closing.snapshot;
    let mut entries: Vec<_> = snapshot.entries.iter().collect();
    entries.sort_by_cached_key(|entry| {
        std::cmp::Reverse(entry.current_value_in_currency(currency, &snapshot.exchange_rates))
    });
    html! {
        <details class="mt-3">
            <summary>{"Closing holdings and invested amounts"}</summary>
            <div class="table-responsive mt-2" tabindex="0" role="region" aria-label="Closing holdings">
                <table class="table table-sm">
                    <thead>
                        <tr>
                            <th scope="col">{"Platform"}</th>
                            <th scope="col" class="text-end">{format!("Invested {currency}")}</th>
                            <th scope="col" class="text-end">{format!("Closing {currency}")}</th>
                            <th scope="col" class="text-end">{format!("Gain/loss {currency}")}</th>
                            <th scope="col" class="text-end">{"Gain/loss %"}</th>
                        </tr>
                    </thead>
                    <tbody>
                        {for entries.into_iter().map(|entry| {
                            let invested = entry.invested_in_currency(currency, &snapshot.exchange_rates);
                            let value = entry.current_value_in_currency(currency, &snapshot.exchange_rates);
                            let gain = value.zip(invested).and_then(|(value, invested)| value.checked_sub(invested));
                            html! {
                                <tr>
                                    <th scope="row" class="platform-name"><bdi>{&entry.platform}</bdi>{format!(" ({})", entry.currency)}</th>
                                    <td class="amount">{amount(invested)}</td>
                                    <td class="amount">{amount(value)}</td>
                                    {change_cell(gain, signed_amount)}
                                    {change_cell(entry.profit_loss_percent(), percent)}
                                </tr>
                            }
                        })}
                    </tbody>
                </table>
            </div>
        </details>
    }
}

fn cash_flow_details(period: &CashFlowPeriod) -> Html {
    if period.cash_flows.is_empty() {
        return html! { <p class="small text-body-secondary mb-0">{"No cash flows recorded in this period."}</p> };
    }
    html! {
        <details class="mt-3">
            <summary>{format!("Recorded cash flows ({})", period.cash_flows.len())}</summary>
            <p class="small text-body-secondary my-2">
                {"Flows follow the workbook’s same-day inclusion rules where known."}
            </p>
            <div class="table-responsive" tabindex="0" role="region" aria-label="Recorded cash flows">
                <table class="table table-sm">
                    <thead>
                        <tr>
                            <th scope="col">{"Date"}</th>
                            <th scope="col">{"Platform"}</th>
                            <th scope="col" class="text-end">{"Amount in original currency"}</th>
                        </tr>
                    </thead>
                    <tbody>
                        {for period.cash_flows.iter().map(|flow| html! {
                            <tr key={flow.source_id.clone()}>
                                <td>
                                    {format_date_locale(flow.date)}
                                    if flow.uncertain_boundary {
                                        <small class="d-block text-body-secondary">{"Snapshot timing unclear"}</small>
                                    }
                                </td>
                                <th scope="row">{&flow.platform}</th>
                                <td class="amount">{format!("{} {}", signed_amount(Some(flow.amount)), flow.currency)}</td>
                            </tr>
                        })}
                    </tbody>
                </table>
            </div>
        </details>
    }
}

fn change_cell(value: Option<Decimal>, format: fn(Option<Decimal>) -> String) -> Html {
    html! { <td class={classes!("amount", change_class(value))}>{format(value)}</td> }
}

fn amount(value: Option<Decimal>) -> String {
    value
        .map(|amount| DashboardStats::format_decimal(amount.round_dp(2)))
        .unwrap_or_else(|| "—".into())
}

fn signed_amount(value: Option<Decimal>) -> String {
    let rounded = value.map(|amount| amount.round_dp(2));
    let formatted = amount(rounded);
    if rounded.is_some_and(|amount| amount > Decimal::ZERO) {
        format!("+{formatted}")
    } else {
        formatted
    }
}

fn percent(value: Option<Decimal>) -> String {
    value
        .map(|value| DashboardStats::format_percent(value.round_dp(2)))
        .unwrap_or_else(|| "—".into())
}

fn change_class(amount: Option<Decimal>) -> Option<&'static str> {
    amount.map(|amount| amount.round_dp(2)).and_then(|amount| {
        if amount > Decimal::ZERO {
            Some("text-success")
        } else if amount < Decimal::ZERO {
            Some("text-danger")
        } else {
            None
        }
    })
}
