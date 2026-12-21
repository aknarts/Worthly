use rust_decimal::{prelude::ToPrimitive, Decimal};
use serde_json::json;
use wasm_bindgen::JsValue;
use web_sys::HtmlCanvasElement;
use yew::prelude::*;

use super::chart_js::Chart;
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
    let available = use_state(|| true);
    {
        let node = node.clone();
        let available = available.clone();
        use_effect_with(props.clone(), move |props| {
            let chart = node
                .cast::<HtmlCanvasElement>()
                .and_then(|canvas| render(&canvas, props));
            available.set(chart.is_some());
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
                <div class={classes!("earnings-chart", (!*available).then_some("d-none"))}>
                    <canvas ref={node} role="img"
                        aria-label={format!("Monthly net pay and bank transfers in {}. Monthly history is on the Earnings page.", props.currency)} />
                </div>
                if !*available {
                    <p class="small text-body-secondary mb-0">{"Chart unavailable. See Earnings for monthly history."}</p>
                }
            </div>
        </section>
    }
}

fn render(canvas: &HtmlCanvasElement, props: &EarningsChartProps) -> Option<Chart> {
    let (text, grid, net_color, transfer_color) = match props.theme {
        Theme::Light => ("#495057", "#dee2e6", "#0f766e", "#31599f"),
        Theme::Dark => ("#ced4da", "#414952", "#50bfb0", "#8eafff"),
    };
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
                { "label": "Net pay", "data": amounts(|point| point.net), "borderColor": net_color,
                    "backgroundColor": net_color, "spanGaps": false, "pointRadius": 3 },
                { "label": "Bank transfer", "data": amounts(|point| point.transfer), "borderColor": transfer_color,
                    "backgroundColor": transfer_color, "borderDash": [5, 3], "spanGaps": false, "pointRadius": 3 }
            ]
        },
        "options": {
            "responsive": true,
            "maintainAspectRatio": false,
            "animation": false,
            "plugins": { "legend": { "labels": { "color": text } } },
            "scales": {
                "x": { "ticks": { "color": text }, "grid": { "display": false } },
                "y": { "ticks": { "color": text }, "grid": { "color": grid },
                    "title": { "display": true, "text": props.currency.code(), "color": text } }
            }
        }
    });
    let context = canvas.get_context("2d").ok().flatten()?;
    let config = js_sys::JSON::parse(&config.to_string()).ok()?;
    Chart::new(&JsValue::from(context), &config)
}
