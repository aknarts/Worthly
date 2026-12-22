use rust_decimal::Decimal;
use serde_json::Value;
use wasm_bindgen::JsValue;
use web_sys::HtmlCanvasElement;
use yew::prelude::*;

use super::chart_js::{use_chart_library, Chart, ChartData, ChartLibrary, ChartLoading};
use crate::{models::Currency, utils::DashboardStats};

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
    let has_data = props.points.iter().any(|(_, amount)| amount.is_some());
    let library = use_chart_library(has_data);
    let rendered = use_state_eq(|| true);
    let unavailable = library == ChartLibrary::Unavailable || !*rendered;
    {
        let canvas = canvas.clone();
        let rendered = rendered.setter();
        use_effect_with(
            (has_data, library, props.config.clone()),
            move |(has_data, library, config)| {
                let chart = if *has_data && *library == ChartLibrary::Ready {
                    let chart = canvas.cast::<HtmlCanvasElement>().and_then(|canvas| {
                        let context: JsValue = canvas.get_context("2d").ok().flatten()?.into();
                        let config = js_sys::JSON::parse(&config.to_string()).ok()?;
                        Chart::new(&context, &config)
                    });
                    rendered.set(chart.is_some());
                    chart
                } else {
                    None
                };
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
            <div class={classes!("portfolio-chart", (!has_data || unavailable).then_some("d-none"))}>
                if library == ChartLibrary::Loading {
                    <ChartLoading />
                } else if library == ChartLibrary::Ready {
                    <canvas ref={canvas} role="img"
                        aria-label={format!("{} in {}", props.title, props.currency)} />
                }
            </div>
            if !has_data {
                <p class="text-body-secondary mb-2">{"No values to chart."}</p>
            } else if unavailable {
                <p class="text-body-secondary mb-2" role="status">{"Chart unavailable. The values are available below."}</p>
            }
            if !props.points.is_empty() {
                <ChartData label={format!("View {} data", props.value_heading.to_ascii_lowercase())}
                    show_fallback={!has_data || unavailable}>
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
                                        {amount.map(|value| DashboardStats::format_decimal(value.round_dp(2)))
                                            .unwrap_or_else(|| "Unavailable".to_owned())}
                                    </td>
                                </tr>
                            })}
                        </tbody>
                    </table>
                </ChartData>
            }
        </>
    }
}
