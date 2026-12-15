use std::{cell::Cell, rc::Rc};

use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlSelectElement;
use yew::prelude::*;

use crate::{
    components::charts::DividendChart,
    hooks::Theme,
    services::backend::{self, DividendSummary},
};

#[derive(Properties, PartialEq)]
pub struct DividendChartsProps {
    pub on_expired: Callback<()>,
    pub theme: Theme,
}

#[function_component(DividendCharts)]
pub fn dividend_charts(props: &DividendChartsProps) -> Html {
    let result = use_state(|| None::<Result<DividendSummary, String>>);
    let year = use_state(|| None::<i32>);

    {
        let result = result.clone();
        use_effect_with(props.on_expired.clone(), move |on_expired| {
            let active = Rc::new(Cell::new(true));
            let pending = active.clone();
            let on_expired = on_expired.clone();
            spawn_local(async move {
                let summary = backend::load_dividend_summary().await;
                if pending.get() {
                    match summary {
                        Ok(data) => result.set(Some(Ok(data))),
                        Err(error) if error.signed_out() => on_expired.emit(()),
                        Err(error) => result.set(Some(Err(error.message))),
                    }
                }
            });
            move || active.set(false)
        });
    }

    let summary = match result.as_ref() {
        None => {
            return html! { <p class="text-body-secondary" role="status">{"Loading dividend charts…"}</p> }
        }
        Some(Err(message)) => {
            return html! { <p class="alert alert-warning" role="alert">{format!("Could not load dividend charts. {message}")}</p> }
        }
        Some(Ok(summary)) => summary,
    };
    let Some(period) = summary.periods.iter().find(|period| period.year == *year) else {
        return Html::default();
    };

    let change_year = Callback::from(move |event: Event| {
        if let Some(select) = event
            .target()
            .and_then(|target| target.dyn_into::<HtmlSelectElement>().ok())
        {
            year.set(select.value().parse().ok());
        }
    });
    let year_value = period.year.map(|year| year.to_string()).unwrap_or_default();
    let (timeline_title, timeline_label) = if period.year.is_some() {
        ("Gross dividends by month", "Month")
    } else {
        ("Gross dividends by year", "Year")
    };

    html! {
        <section class="mb-4" aria-labelledby="dividend-overview">
            <div class="d-flex flex-wrap gap-3 justify-content-between align-items-end mb-3">
                <div>
                    <h2 id="dividend-overview" class="h5 mb-1">{"Dividend overview"}</h2>
                    <p class="mb-0 text-body-secondary small">
                        {if period.missing_rates > 0 { "Gross total with available rates " } else { "Gross total " }}
                        <strong class="text-body">
                            {period.gross.as_ref().map(|gross| format!("{gross} {}", summary.currency))
                                .unwrap_or_else(|| "Unavailable".into())}
                        </strong>
                    </p>
                </div>
                <div>
                    <label for="dividend-chart-year" class="form-label small mb-1">{"Period"}</label>
                    <select id="dividend-chart-year" class="form-select form-select-sm" onchange={change_year}>
                        <option value="" selected={year_value.is_empty()}>{"All years"}</option>
                        {for summary.periods.iter().filter_map(|period| period.year).map(|year| {
                            let label = year.to_string();
                            html! { <option value={label.clone()} selected={label == year_value}>{label}</option> }
                        })}
                    </select>
                </div>
            </div>
            if period.missing_rates > 0 {
                <p class="alert alert-warning">
                    {format!("Historical exchange rate coverage excludes {} of the payments in this period.", period.missing_rates)}
                </p>
            }
            if period.gross.is_some() {
                <div class="row g-3">
                    <div class="col-lg-7">
                        <DividendChart title={timeline_title} group_label={timeline_label} currency={summary.currency.clone()}
                            points={period.timeline.clone()} theme={props.theme} />
                    </div>
                    <div class="col-lg-5">
                        <DividendChart title="Top tickers by gross dividends" group_label="Ticker" currency={summary.currency.clone()}
                            points={period.tickers.clone()} theme={props.theme} horizontal={true} />
                    </div>
                </div>
            }
        </section>
    }
}
