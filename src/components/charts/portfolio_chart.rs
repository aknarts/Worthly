use rust_decimal::Decimal;
use serde_json::Value;
use wasm_bindgen::JsValue;
use web_sys::HtmlCanvasElement;
use yew::prelude::*;

use super::chart_js::Chart;
use crate::models::Currency;

#[derive(Clone, Properties, PartialEq)]
pub struct PortfolioChartProps {
    pub title: &'static str,
    pub label_heading: &'static str,
    pub value_heading: &'static str,
    pub currency: Currency,
    pub points: Vec<(String, Option<Decimal>)>,
    pub config: Value,
}

#[function_component(PortfolioChart)]
pub fn portfolio_chart(props: &PortfolioChartProps) -> Html {
    let canvas = use_node_ref();
    let available = use_state(|| true);
    let has_data = props.points.iter().any(|(_, amount)| amount.is_some());
    {
        let canvas = canvas.clone();
        let available = available.clone();
        use_effect_with(
            (has_data, props.config.clone()),
            move |(has_data, config)| {
                let chart = if *has_data {
                    canvas.cast::<HtmlCanvasElement>().and_then(|canvas| {
                        let context: JsValue = canvas.get_context("2d").ok().flatten()?.into();
                        let config = js_sys::JSON::parse(&config.to_string()).ok()?;
                        Chart::new(&context, &config)
                    })
                } else {
                    None
                };
                available.set(chart.is_some());
                move || {
                    if let Some(chart) = chart {
                        chart.destroy();
                    }
                }
            },
        );
    }

    html! {
        <>
            <div class={classes!("portfolio-chart", (!(has_data && *available)).then_some("d-none"))}>
                <canvas ref={canvas} role="img" aria-label={format!("{} in {}", props.title, props.currency)} />
            </div>
            if !has_data {
                <p class="text-body-secondary mb-2">{"No values to chart."}</p>
            } else if !*available {
                <p class="text-body-secondary mb-2" role="status">{"Chart unavailable. The values are available below."}</p>
            }
            if !props.points.is_empty() {
                <details class="mt-2" open={!*available}>
                    <summary class="small">{format!("View {} data", props.value_heading.to_ascii_lowercase())}</summary>
                    <table class="table table-sm mb-0 mt-2">
                        <caption class="visually-hidden">{props.title}</caption>
                        <thead>
                            <tr>
                                <th scope="col">{props.label_heading}</th>
                                <th scope="col" class="text-end">{format!("{} ({})", props.value_heading, props.currency)}</th>
                            </tr>
                        </thead>
                        <tbody>
                            {for props.points.iter().map(|(label, amount)| html! {
                                <tr>
                                    <th scope="row" class="fw-normal text-break"><bdi>{label}</bdi></th>
                                    <td class="text-end text-break">
                                        {amount.map(|value| value.normalize().to_string()).unwrap_or_else(|| "Unavailable".to_owned())}
                                    </td>
                                </tr>
                            })}
                        </tbody>
                    </table>
                </details>
            }
        </>
    }
}
