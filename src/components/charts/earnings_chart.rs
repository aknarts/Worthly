use rust_decimal::{prelude::ToPrimitive, Decimal};
use serde_json::json;
use wasm_bindgen::JsValue;
use web_sys::HtmlCanvasElement;
use yew::prelude::*;

use super::chart_js::{use_chart_library, Chart, ChartLibrary, ChartLoading, ChartPalette};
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
                    }
                    <canvas ref={node} role="img" aria-hidden={(library == ChartLibrary::Loading).to_string()}
                        aria-label={format!("Monthly net pay and bank transfers in {}. Monthly history is on the Earnings page.", props.currency)} />
                </div>
                if unavailable {
                    <p class="small text-body-secondary mb-0">{"Chart unavailable. See Earnings for monthly history."}</p>
                }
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
