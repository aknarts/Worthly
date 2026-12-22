use serde_json::json;
use std::collections::HashMap;
use web_sys::HtmlCanvasElement;
use yew::prelude::*;

use super::chart_js::{Chart, ChartPalette};
use crate::hooks::Theme;
use crate::models::{Currency, PortfolioSnapshot};

#[derive(Clone, Properties, PartialEq)]
pub struct AllocationChartProps {
    pub snapshot: PortfolioSnapshot,
    pub currency: Currency,
    pub theme: Theme,
}

#[function_component(AllocationChart)]
pub fn allocation_chart(props: &AllocationChartProps) -> Html {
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

fn render(canvas: &HtmlCanvasElement, props: &AllocationChartProps) -> Option<Chart> {
    let palette = ChartPalette::for_theme(props.theme);
    let mut platform_values: HashMap<&str, f64> = HashMap::new();
    for entry in &props.snapshot.entries {
        let value = entry
            .current_value_in_currency(props.currency, &props.snapshot.exchange_rates)
            .unwrap_or_default()
            .to_string()
            .parse::<f64>()
            .unwrap_or_default();
        *platform_values.entry(&entry.platform).or_default() += value;
    }
    let mut platforms: Vec<_> = platform_values.into_iter().collect();
    platforms.sort_by(|(name_a, a), (name_b, b)| b.total_cmp(a).then_with(|| name_a.cmp(name_b)));
    let (labels, values): (Vec<_>, Vec<_>) = platforms.into_iter().unzip();
    let colors: Vec<_> = palette
        .allocation
        .into_iter()
        .cycle()
        .take(values.len())
        .collect();
    let config = json!({
        "type": "doughnut",
        "data": {
            "labels": labels,
            "datasets": [{
                "label": "Value",
                "data": values,
                "backgroundColor": colors,
                "borderColor": palette.surface,
                "borderWidth": 2
            }]
        },
        "options": {
            "responsive": true,
            "maintainAspectRatio": false,
            "plugins": { "legend": {
                "position": "bottom",
                "maxHeight": 110,
                "labels": { "color": palette.text, "boxWidth": 14 }
            } }
        }
    });
    let context = canvas.get_context("2d").ok().flatten()?;
    let config = js_sys::JSON::parse(&config.to_string()).ok()?;
    Chart::new(&context.into(), &config)
}
