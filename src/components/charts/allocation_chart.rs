use std::collections::HashMap;
use wasm_bindgen::JsValue;
use web_sys::HtmlCanvasElement;
use yew::prelude::*;

use super::chart_js::Chart;
use crate::models::{Currency, PortfolioSnapshot};

#[derive(Properties, PartialEq)]
pub struct AllocationChartProps {
    pub snapshot: PortfolioSnapshot,
    pub currency: Currency,
}

#[function_component(AllocationChart)]
pub fn allocation_chart(props: &AllocationChartProps) -> Html {
    let canvas_ref = use_node_ref();
    let chart_instance = use_mut_ref(|| None::<Chart>);

    {
        let canvas_ref = canvas_ref.clone();
        let snapshot = props.snapshot.clone();
        let currency = props.currency;
        let chart_instance = chart_instance.clone();

        use_effect_with((snapshot.clone(), currency), move |_| {
            if let Some(canvas) = canvas_ref.cast::<HtmlCanvasElement>() {
                // Destroy existing chart if any
                if let Some(chart) = chart_instance.borrow_mut().take() {
                    chart.destroy();
                }

                // Prepare data - group by platform
                let mut platform_values: HashMap<String, f64> = HashMap::new();

                for entry in &snapshot.entries {
                    let value = entry
                        .current_value_in_currency(currency, &snapshot.exchange_rates)
                        .unwrap_or_default()
                        .to_string()
                        .parse::<f64>()
                        .unwrap_or(0.0);

                    *platform_values.entry(entry.platform.clone()).or_insert(0.0) += value;
                }

                // Sort by value descending
                let mut sorted_platforms: Vec<_> = platform_values.into_iter().collect();
                sorted_platforms.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());

                let labels: Vec<String> = sorted_platforms
                    .iter()
                    .map(|(name, _)| name.clone())
                    .collect();
                let data: Vec<f64> = sorted_platforms.iter().map(|(_, value)| *value).collect();

                // Color palette
                let colors = vec![
                    "rgb(255, 99, 132)",
                    "rgb(54, 162, 235)",
                    "rgb(255, 205, 86)",
                    "rgb(75, 192, 192)",
                    "rgb(153, 102, 255)",
                    "rgb(255, 159, 64)",
                    "rgb(201, 203, 207)",
                    "rgb(100, 181, 246)",
                    "rgb(129, 199, 132)",
                    "rgb(255, 138, 101)",
                ];

                // Create Chart.js config
                let config = js_sys::Object::new();

                // Set type
                js_sys::Reflect::set(&config, &"type".into(), &"doughnut".into()).ok();

                // Create data object
                let data_obj = js_sys::Object::new();
                let labels_array =
                    js_sys::Array::from_iter(labels.iter().map(|s| JsValue::from_str(s)));
                js_sys::Reflect::set(&data_obj, &"labels".into(), &labels_array).ok();

                // Create datasets array
                let datasets_array = js_sys::Array::new();
                let dataset = js_sys::Object::new();

                js_sys::Reflect::set(&dataset, &"label".into(), &"Value".into()).ok();

                let data_array =
                    js_sys::Array::from_iter(data.iter().map(|&v| JsValue::from_f64(v)));
                js_sys::Reflect::set(&dataset, &"data".into(), &data_array).ok();

                // Background colors
                let colors_array = js_sys::Array::from_iter(
                    colors
                        .iter()
                        .cycle()
                        .take(data.len())
                        .map(|c| JsValue::from_str(c)),
                );
                js_sys::Reflect::set(&dataset, &"backgroundColor".into(), &colors_array).ok();

                // Border colors (slightly darker)
                let border_colors = colors
                    .iter()
                    .map(|c| c.replace("rgb", "rgba").replace(")", ", 0.8)"))
                    .collect::<Vec<_>>();
                let border_colors_array = js_sys::Array::from_iter(
                    border_colors
                        .iter()
                        .cycle()
                        .take(data.len())
                        .map(|c| JsValue::from_str(c)),
                );
                js_sys::Reflect::set(&dataset, &"borderColor".into(), &border_colors_array).ok();
                js_sys::Reflect::set(&dataset, &"borderWidth".into(), &JsValue::from_f64(1.0)).ok();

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
                let legend_position = js_sys::Object::new();
                js_sys::Reflect::set(&legend_position, &"position".into(), &"right".into()).ok();
                js_sys::Reflect::set(&legend, &"position".into(), &"right".into()).ok();
                js_sys::Reflect::set(&plugins, &"legend".into(), &legend).ok();

                js_sys::Reflect::set(&options, &"plugins".into(), &plugins).ok();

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
