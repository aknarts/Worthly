use rust_decimal::{prelude::ToPrimitive, Decimal};
use serde_json::json;
use wasm_bindgen::JsValue;
use web_sys::HtmlCanvasElement;
use yew::prelude::*;

use super::chart_js::{
    use_chart_library, Chart, ChartData, ChartLibrary, ChartLoading, ChartPalette,
};
use crate::{hooks::Theme, models::Currency};

#[derive(Clone, PartialEq)]
pub struct EarningsPoint {
    pub month: String,
    pub net: Option<Decimal>,
    pub transfer: Option<Decimal>,
}

#[derive(Clone, Properties, PartialEq)]
pub struct EarningsChartProps {
    pub points: Vec<EarningsPoint>,
    pub currency: Currency,
    pub theme: Theme,
}

#[function_component(EarningsChart)]
pub fn earnings_chart(props: &EarningsChartProps) -> Html {
    let node = use_node_ref();
    let library = use_chart_library(true);
    let rendered = use_state_eq(|| true);
    let unavailable = library == ChartLibrary::Unavailable || !*rendered;
    {
        let node = node.clone();
        let rendered = rendered.setter();
        use_effect_with((library, props.clone()), move |(library, props)| {
            let chart = if *library == ChartLibrary::Ready {
                let chart = node
                    .cast::<HtmlCanvasElement>()
                    .and_then(|canvas| render(&canvas, props));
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
        });
    }

    html! {
        <section class="card mb-4" aria-labelledby="earnings-chart-title">
            <div class="card-body">
                <h2 class="h5" id="earnings-chart-title">{"Monthly pay"}</h2>
                <div class={classes!("earnings-chart", unavailable.then_some("d-none"))}>
                    if library == ChartLibrary::Loading {
                        <ChartLoading />
                    } else if library == ChartLibrary::Ready {
                        <canvas ref={node} role="img"
                            aria-label={format!("Monthly net pay and bank transfers in {}.", props.currency)} />
                    }
                </div>
                if unavailable {
                    <p class="text-body-secondary mb-2" role="status">{"Chart unavailable. The values are available below."}</p>
                }
                <ChartData label="View monthly pay data" show_fallback={unavailable}>
                    <table class="table table-sm mb-0 mt-2">
                        <caption class="visually-hidden">{format!("Monthly pay in {}", props.currency)}</caption>
                        <thead>
                            <tr>
                                <th scope="col">{"Month"}</th>
                                <th scope="col" class="text-end">{format!("Net pay ({})", props.currency)}</th>
                                <th scope="col" class="text-end">{format!("Bank transfer ({})", props.currency)}</th>
                            </tr>
                        </thead>
                        <tbody>
                            {for props.points.iter().map(|point| html! {
                                <tr>
                                    <th scope="row" class="fw-normal">{&point.month}</th>
                                    {for [point.net, point.transfer].into_iter().map(|amount| html! {
                                        <td class="text-end text-break">
                                            {amount.map(|value| value.normalize().to_string()).unwrap_or_else(|| "Unavailable".to_owned())}
                                        </td>
                                    })}
                                </tr>
                            })}
                        </tbody>
                    </table>
                </ChartData>
            </div>
        </section>
    }
}

fn render(canvas: &HtmlCanvasElement, props: &EarningsChartProps) -> Option<Chart> {
    let palette = ChartPalette::for_theme(props.theme);
    let amounts = |value: fn(&EarningsPoint) -> Option<Decimal>| {
        props
            .points
            .iter()
            .map(|point| value(point).and_then(|amount| amount.to_f64()))
            .collect::<Vec<_>>()
    };
    let config = json!({
        "type": "line",
        "data": {
            "labels": props.points.iter().map(|point| &point.month).collect::<Vec<_>>(),
            "datasets": [
                { "label": "Net pay", "data": amounts(|point| point.net), "borderColor": palette.income,
                    "backgroundColor": palette.income, "spanGaps": false, "pointRadius": 3 },
                { "label": "Bank transfer", "data": amounts(|point| point.transfer), "borderColor": palette.transfer,
                    "backgroundColor": palette.transfer, "borderDash": [5, 3], "spanGaps": false, "pointRadius": 3 }
            ]
        },
        "options": {
            "responsive": true,
            "maintainAspectRatio": false,
            "animation": false,
            "plugins": { "legend": { "labels": { "color": palette.text } } },
            "scales": {
                "x": { "ticks": { "color": palette.text }, "grid": { "display": false } },
                "y": { "ticks": { "color": palette.text }, "grid": { "color": palette.grid },
                    "title": { "display": true, "text": props.currency.code(), "color": palette.text } }
            }
        }
    });
    let context = canvas.get_context("2d").ok().flatten()?;
    let config = js_sys::JSON::parse(&config.to_string()).ok()?;
    Chart::new(&JsValue::from(context), &config)
}
