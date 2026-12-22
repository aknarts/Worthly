use serde_json::json;
use web_sys::HtmlCanvasElement;
use yew::prelude::*;

use super::chart_js::{Chart, ChartPalette};
use crate::hooks::Theme;
use crate::models::{Currency, StoredSnapshot};
use crate::utils::format_date_locale;

#[derive(Clone, Properties, PartialEq)]
pub struct NetWorthChartProps {
    pub snapshots: Vec<StoredSnapshot>,
    pub currency: Currency,
    pub theme: Theme,
}

#[function_component(NetWorthChart)]
pub fn net_worth_chart(props: &NetWorthChartProps) -> Html {
    let canvas = use_node_ref();
    {
        let canvas = canvas.clone();
        use_effect_with(props.clone(), move |props| {
            let chart = canvas
                .cast::<HtmlCanvasElement>()
                .and_then(|canvas| render(&canvas, props));
            move || {
                if let Some(chart) = chart {
                    chart.destroy();
                }
            }
        });
    }

    html! {
        <div style="position: relative; height: 300px;">
            <canvas ref={canvas}></canvas>
        </div>
    }
}

fn render(canvas: &HtmlCanvasElement, props: &NetWorthChartProps) -> Option<Chart> {
    let palette = ChartPalette::for_theme(props.theme);
    let mut snapshots: Vec<_> = props.snapshots.iter().collect();
    snapshots.sort_by_key(|stored| stored.snapshot.date);
    let labels: Vec<_> = snapshots
        .iter()
        .map(|stored| format_date_locale(stored.snapshot.date))
        .collect();
    let values: Vec<_> = snapshots
        .iter()
        .map(|stored| {
            stored
                .snapshot
                .total_value_in_currency(props.currency)
                .and_then(|value| value.to_string().parse::<f64>().ok())
        })
        .collect();
    let config = json!({
        "type": "line",
        "data": {
            "labels": labels,
            "datasets": [{
                "label": format!("Net Worth ({})", props.currency.symbol()),
                "data": values,
                "borderColor": palette.net_worth,
                "backgroundColor": palette.net_worth_fill,
                "pointBackgroundColor": palette.net_worth,
                "tension": 0.1,
                "fill": true
            }]
        },
        "options": {
            "responsive": true,
            "maintainAspectRatio": false,
            "plugins": { "legend": { "labels": { "color": palette.text } } },
            "scales": {
                "x": { "ticks": { "color": palette.text }, "grid": { "color": palette.grid } },
                "y": { "ticks": { "color": palette.text }, "grid": { "color": palette.grid }, "beginAtZero": false }
            }
        }
    });
    let context = canvas.get_context("2d").ok().flatten()?;
    let config = js_sys::JSON::parse(&config.to_string()).ok()?;
    Chart::new(&context.into(), &config)
}
