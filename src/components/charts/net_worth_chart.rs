use serde_json::json;
use wasm_bindgen::JsValue;
use web_sys::HtmlCanvasElement;
use yew::prelude::*;

use super::chart_js::Chart;
use crate::hooks::Theme;
use crate::models::{Currency, StoredSnapshot};
use crate::utils::format_compact_date_locale;

#[derive(Properties, PartialEq)]
pub struct NetWorthChartProps {
    pub snapshots: Vec<StoredSnapshot>,
    pub currency: Currency,
    pub theme: Theme,
}

#[function_component(NetWorthChart)]
pub fn net_worth_chart(props: &NetWorthChartProps) -> Html {
    let canvas_ref = use_node_ref();
    let chart_instance = use_mut_ref(|| None::<Chart>);

    {
        let canvas_ref = canvas_ref.clone();
        let snapshots = props.snapshots.clone();
        let currency = props.currency;
        let theme = props.theme;
        let chart_instance = chart_instance.clone();

        use_effect_with((snapshots.clone(), currency, theme), move |_| {
            if let Some(canvas) = canvas_ref.cast::<HtmlCanvasElement>() {
                // Destroy existing chart if any
                if let Some(chart) = chart_instance.borrow_mut().take() {
                    chart.destroy();
                }

                // Prepare data - sort by date ascending
                let mut sorted_snapshots = snapshots.clone();
                sorted_snapshots.sort_by_key(|s| s.snapshot.date);

                let labels: Vec<String> = sorted_snapshots
                    .iter()
                    .map(|s| format_compact_date_locale(s.snapshot.date))
                    .collect();

                let data = sorted_snapshots
                    .iter()
                    .map(|s| {
                        s.snapshot
                            .total_value_in_currency(currency)
                            .and_then(|value| value.to_string().parse::<f64>().ok())
                            .map(JsValue::from_f64)
                            .unwrap_or(JsValue::NULL)
                    })
                    .collect::<js_sys::Array>();

                // Create Chart.js config
                let config = js_sys::Object::new();

                // Set type
                js_sys::Reflect::set(&config, &"type".into(), &"line".into()).ok();

                // Create data object
                let data_obj = js_sys::Object::new();
                let labels_array =
                    js_sys::Array::from_iter(labels.iter().map(|s| JsValue::from_str(s)));
                js_sys::Reflect::set(&data_obj, &"labels".into(), &labels_array).ok();

                // Create datasets array
                let datasets_array = js_sys::Array::new();
                let dataset = js_sys::Object::new();

                js_sys::Reflect::set(
                    &dataset,
                    &"label".into(),
                    &format!("Net Worth ({})", currency.symbol()).into(),
                )
                .ok();

                js_sys::Reflect::set(&dataset, &"data".into(), &data).ok();

                js_sys::Reflect::set(&dataset, &"borderColor".into(), &"rgb(75, 192, 192)".into())
                    .ok();
                js_sys::Reflect::set(
                    &dataset,
                    &"backgroundColor".into(),
                    &"rgba(75, 192, 192, 0.2)".into(),
                )
                .ok();
                js_sys::Reflect::set(&dataset, &"tension".into(), &JsValue::from_f64(0.1)).ok();
                js_sys::Reflect::set(&dataset, &"fill".into(), &JsValue::from_bool(true)).ok();

                datasets_array.push(&dataset);
                js_sys::Reflect::set(&data_obj, &"datasets".into(), &datasets_array).ok();
                js_sys::Reflect::set(&config, &"data".into(), &data_obj).ok();

                let (text, grid) = match theme {
                    Theme::Light => ("#495057", "#dee2e6"),
                    Theme::Dark => ("#ced4da", "#414952"),
                };
                let options = json!({
                    "responsive": true,
                    "maintainAspectRatio": false,
                    "plugins": { "legend": { "labels": { "color": text } } },
                    "scales": {
                        "x": { "ticks": { "color": text, "maxRotation": 0 }, "grid": { "display": false } },
                        "y": { "ticks": { "color": text }, "grid": { "color": grid }, "beginAtZero": false }
                    }
                });
                if let Ok(options) = js_sys::JSON::parse(&options.to_string()) {
                    js_sys::Reflect::set(&config, &"options".into(), &options).ok();
                }

                // Get canvas context
                if let Ok(Some(ctx)) = canvas.get_context("2d") {
                    let ctx: JsValue = ctx.into();
                    // Create chart (if Chart.js is loaded)
                    if let Some(chart) = Chart::new(&ctx, &config) {
                        *chart_instance.borrow_mut() = Some(chart);
                    }
                }
            }

            || ()
        });
    }

    html! {
        <div class="net-worth-chart">
            <canvas ref={canvas_ref}></canvas>
        </div>
    }
}
