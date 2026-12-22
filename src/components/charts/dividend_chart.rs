use serde_json::json;
use wasm_bindgen::{closure::Closure, JsValue};
use web_sys::HtmlCanvasElement;
use yew::prelude::*;

use super::chart_js::{use_chart_library, Chart, ChartLibrary, ChartLoading, ChartPalette};
use crate::{hooks::Theme, services::backend::DividendPoint};

#[derive(Clone, Properties, PartialEq)]
pub struct DividendChartProps {
    pub title: &'static str,
    pub group_label: &'static str,
    pub currency: String,
    pub points: Vec<DividendPoint>,
    pub theme: Theme,
    #[prop_or_default]
    pub horizontal: bool,
}

#[function_component(DividendChart)]
pub fn dividend_chart(props: &DividendChartProps) -> Html {
    let canvas = use_node_ref();
    let library = use_chart_library(true);
    let rendered = use_state_eq(|| true);
    let unavailable = library == ChartLibrary::Unavailable || !*rendered;

    {
        let canvas = canvas.clone();
        let rendered = rendered.setter();
        use_effect_with((library, props.clone()), move |(library, props)| {
            let chart = if *library == ChartLibrary::Ready {
                let exact = props.points.clone();
                let currency = props.currency.clone();
                let tooltip = Closure::<dyn Fn(JsValue) -> String>::new(move |context| {
                    let index = js_sys::Reflect::get(&context, &"dataIndex".into())
                        .ok()
                        .and_then(|value| value.as_f64())
                        .map(|index| index as usize);
                    index
                        .and_then(|index| exact.get(index))
                        .and_then(|point| point.amount.as_deref())
                        .map(|amount| format!("{amount} {currency}"))
                        .unwrap_or_default()
                });
                let chart = canvas
                    .cast::<HtmlCanvasElement>()
                    .and_then(|canvas| render_chart(&canvas, props, tooltip.as_ref()));
                rendered.set(chart.is_some());
                chart.map(|chart| (chart, tooltip))
            } else {
                None
            };

            move || {
                if let Some((chart, _tooltip)) = chart {
                    chart.destroy();
                }
            }
        });
    }

    html! {
        <section class="card h-100">
            <div class="card-body">
                <h3 class="h6 mb-3">{props.title}</h3>
                <div class={classes!("dividend-chart", unavailable.then_some("d-none"))}>
                    if library == ChartLibrary::Loading {
                        <ChartLoading />
                    }
                    <canvas ref={canvas} role="img" aria-hidden={(library == ChartLibrary::Loading).to_string()}
                        aria-label={format!("{} in {}", props.title, props.currency)} />
                </div>
                if unavailable {
                    <p class="text-body-secondary mb-2" role="status">{"Chart unavailable. The values are available below."}</p>
                }
                <details class="mt-2">
                    <summary class="small">{format!("View {} data", props.group_label.to_ascii_lowercase())}</summary>
                    <table class="table table-sm mb-0 mt-2">
                        <thead>
                            <tr>
                                <th scope="col">{props.group_label}</th>
                                <th scope="col" class="text-end">{format!("Gross ({})", props.currency)}</th>
                            </tr>
                        </thead>
                        <tbody>
                            {for props.points.iter().map(|point| html! {
                                <tr>
                                    <th scope="row" class="fw-normal text-break">{&point.label}</th>
                                    <td class="text-end text-nowrap">{point.amount.as_deref().unwrap_or("Unavailable")}</td>
                                </tr>
                            })}
                        </tbody>
                    </table>
                </details>
            </div>
        </section>
    }
}

fn render_chart(
    canvas: &HtmlCanvasElement,
    props: &DividendChartProps,
    tooltip: &JsValue,
) -> Option<Chart> {
    let palette = ChartPalette::for_theme(props.theme);
    let labels: Vec<_> = props
        .points
        .iter()
        .map(|point| {
            let mut preview: String = point.label.chars().take(17).collect();
            if point.label.chars().count() > 17 {
                preview.push('…');
            }
            preview
        })
        .collect();
    let values = props
        .points
        .iter()
        .map(|point| point.amount.as_deref().map(str::parse::<f64>).transpose())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let amount_axis = json!({
        "beginAtZero": true,
        "ticks": {"color": palette.text, "maxTicksLimit": 6},
        "grid": {"color": palette.grid}
    });
    let category_axis = json!({
        "ticks": {"color": palette.text, "maxRotation": 0, "autoSkip": !props.horizontal},
        "grid": {"display": false}
    });
    let (index_axis, x, y) = if props.horizontal {
        ("y", amount_axis, category_axis)
    } else {
        ("x", category_axis, amount_axis)
    };
    let config = js_sys::JSON::parse(
        &json!({
            "type": "bar",
            "data": {
                "labels": labels,
                "datasets": [{
                    "data": values,
                    "backgroundColor": palette.income,
                    "borderRadius": 3,
                    "maxBarThickness": if props.horizontal { 18 } else { 42 }
                }]
            },
            "options": {
                "animation": false,
                "indexAxis": index_axis,
                "responsive": true,
                "maintainAspectRatio": false,
                "interaction": {"mode": "index", "axis": index_axis, "intersect": false},
                "scales": {"x": x, "y": y},
                "plugins": {
                    "legend": {"display": false},
                    "tooltip": {"displayColors": false, "callbacks": {}}
                }
            }
        })
        .to_string(),
    )
    .ok()?;
    let options = js_sys::Reflect::get(&config, &"options".into()).ok()?;
    let plugins = js_sys::Reflect::get(&options, &"plugins".into()).ok()?;
    let tooltip_options = js_sys::Reflect::get(&plugins, &"tooltip".into()).ok()?;
    let callbacks = js_sys::Reflect::get(&tooltip_options, &"callbacks".into()).ok()?;
    js_sys::Reflect::set(&callbacks, &"label".into(), tooltip).ok()?;

    let context = canvas.get_context("2d").ok().flatten()?;
    Chart::new(&context.into(), &config)
}
