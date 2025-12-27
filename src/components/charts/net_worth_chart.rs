use wasm_bindgen::JsValue;
use web_sys::HtmlCanvasElement;
use yew::prelude::*;

use super::chart_js::Chart;
use crate::models::{Currency, StoredSnapshot};
use crate::utils::format_date_locale;

#[derive(Properties, PartialEq)]
pub struct NetWorthChartProps {
    pub snapshots: Vec<StoredSnapshot>,
    pub currency: Currency,
}

#[function_component(NetWorthChart)]
pub fn net_worth_chart(props: &NetWorthChartProps) -> Html {
    let canvas_ref = use_node_ref();
    let chart_instance = use_mut_ref(|| None::<Chart>);

    {
        let canvas_ref = canvas_ref.clone();
        let snapshots = props.snapshots.clone();
        let currency = props.currency;
        let chart_instance = chart_instance.clone();

        use_effect_with((snapshots.clone(), currency), move |_| {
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
                    .map(|s| format_date_locale(s.snapshot.date))
                    .collect();

                let data: Vec<f64> = sorted_snapshots
                    .iter()
                    .map(|s| {
                        s.snapshot
                            .total_value_in_currency(currency)
                            .unwrap_or_default()
                            .to_string()
                            .parse::<f64>()
                            .unwrap_or(0.0)
                    })
                    .collect();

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

                let data_array =
                    js_sys::Array::from_iter(data.iter().map(|&v| JsValue::from_f64(v)));
                js_sys::Reflect::set(&dataset, &"data".into(), &data_array).ok();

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

                // Create options
                let options = js_sys::Object::new();
                js_sys::Reflect::set(&options, &"responsive".into(), &JsValue::from_bool(true))
                    .ok();
                js_sys::Reflect::set(
                    &options,
                    &"maintainAspectRatio".into(),
                    &JsValue::from_bool(false),
                )
                .ok();

                // Plugins
                let plugins = js_sys::Object::new();
                let legend = js_sys::Object::new();
                js_sys::Reflect::set(&legend, &"display".into(), &JsValue::from_bool(true)).ok();
                js_sys::Reflect::set(&plugins, &"legend".into(), &legend).ok();

                let title = js_sys::Object::new();
                js_sys::Reflect::set(&title, &"display".into(), &JsValue::from_bool(false)).ok();
                js_sys::Reflect::set(&plugins, &"title".into(), &title).ok();

                js_sys::Reflect::set(&options, &"plugins".into(), &plugins).ok();

                // Scales
                let scales = js_sys::Object::new();
                let y = js_sys::Object::new();
                js_sys::Reflect::set(&y, &"beginAtZero".into(), &JsValue::from_bool(false)).ok();
                js_sys::Reflect::set(&scales, &"y".into(), &y).ok();
                js_sys::Reflect::set(&options, &"scales".into(), &scales).ok();

                js_sys::Reflect::set(&config, &"options".into(), &options).ok();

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
        <div style="position: relative; height: 300px;">
            <canvas ref={canvas_ref}></canvas>
        </div>
    }
}
