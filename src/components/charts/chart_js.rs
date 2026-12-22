use std::{cell::Cell, rc::Rc};

use wasm_bindgen::{prelude::wasm_bindgen, JsCast, JsValue};
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::HtmlElement;
use yew::prelude::*;

use crate::hooks::Theme;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = loadWorthlyCharts)]
    fn load_chart_library() -> js_sys::Promise;
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ChartLibrary {
    Loading,
    Ready,
    Unavailable,
}

#[derive(Clone, PartialEq)]
struct ChartLibraryContext {
    status: ChartLibrary,
    request: Callback<()>,
    retry: Callback<()>,
}

#[derive(Properties, PartialEq)]
pub(crate) struct ChartLibraryProviderProps {
    pub children: Html,
}

#[function_component(ChartLibraryProvider)]
pub(crate) fn chart_library_provider(props: &ChartLibraryProviderProps) -> Html {
    let status = use_state_eq(|| ChartLibrary::Loading);
    let needed = use_state_eq(|| false);
    let attempt = use_state_eq(|| 0u32);
    let request = {
        let needed = needed.setter();
        use_callback((), move |_, _| needed.set(true))
    };
    let retry = {
        let status = status.setter();
        let attempt = attempt.clone();
        use_callback(*attempt, move |(), previous| {
            status.set(ChartLibrary::Loading);
            attempt.set(previous.wrapping_add(1));
        })
    };
    let setter = status.setter();
    use_effect_with((*needed, *attempt), move |(needed, _)| {
        let cancelled = Rc::new(Cell::new(false));
        if *needed {
            let cancelled = cancelled.clone();
            spawn_local(async move {
                let result = JsFuture::from(load_chart_library()).await;
                if !cancelled.get() {
                    setter.set(match result {
                        Ok(value) if value.as_bool() == Some(true) => ChartLibrary::Ready,
                        _ => ChartLibrary::Unavailable,
                    });
                }
            });
        }
        move || cancelled.set(true)
    });
    let context = ChartLibraryContext {
        status: *status,
        request,
        retry,
    };
    html! {
        <ContextProvider<ChartLibraryContext> {context}>
            {props.children.clone()}
        </ContextProvider<ChartLibraryContext>>
    }
}

#[function_component(ChartRecovery)]
pub(crate) fn chart_recovery() -> Html {
    let context = use_context::<ChartLibraryContext>().expect("chart library provider");
    let retried = use_state_eq(|| false);
    let notice = use_node_ref();
    {
        let notice = notice.clone();
        use_effect_with((*retried, context.status), move |(retried, status)| {
            if *retried && *status == ChartLibrary::Loading {
                if let Some(notice) = notice.cast::<HtmlElement>() {
                    let _ = notice.focus();
                }
            }
        });
    }

    if context.status != ChartLibrary::Unavailable && !*retried {
        return Html::default();
    }

    let message = match context.status {
        ChartLibrary::Loading => "Retrying charts…",
        ChartLibrary::Ready => "Charts loaded.",
        ChartLibrary::Unavailable => "Charts could not load. The data tables are still available.",
    };
    let retry = move |_| {
        retried.set(true);
        context.retry.emit(());
    };
    html! {
        <div class="d-flex flex-wrap align-items-center gap-2 mb-3">
            <p class="small text-body-secondary mb-0" role="status" tabindex="-1" ref={notice}>{message}</p>
            if context.status == ChartLibrary::Unavailable {
                <button class="btn btn-sm btn-outline-secondary" type="button" onclick={retry}>{"Retry charts"}</button>
            }
        </div>
    }
}

#[hook]
pub(super) fn use_chart_library(enabled: bool) -> ChartLibrary {
    let context = use_context::<ChartLibraryContext>().expect("chart library provider");
    use_effect_with((enabled, context.request), |(enabled, request)| {
        if *enabled {
            request.emit(());
        }
    });
    context.status
}

#[function_component(ChartLoading)]
pub(super) fn chart_loading() -> Html {
    html! {
        <p class="position-absolute top-50 start-50 translate-middle small text-body-secondary mb-0" role="status">
            {"Loading chart…"}
        </p>
    }
}

#[derive(Properties, PartialEq)]
pub(super) struct ChartDataProps {
    pub label: String,
    pub show_fallback: bool,
    pub children: Children,
}

#[function_component(ChartData)]
pub(super) fn chart_data(props: &ChartDataProps) -> Html {
    let details = use_node_ref();
    {
        let details = details.clone();
        use_effect_with(props.show_fallback, move |show| {
            if *show {
                if let Some(details) = details.cast::<HtmlElement>() {
                    let _ = details.set_attribute("open", "");
                }
            }
        });
    }
    html! {
        <details class="chart-data mt-2" ref={details}>
            <summary class="small">{&props.label}</summary>
            {props.children.clone()}
        </details>
    }
}

/// Chart.js draws to canvas, so it needs resolved colors for the active theme.
pub(super) struct ChartPalette {
    pub text: &'static str,
    pub grid: &'static str,
    pub surface: &'static str,
    pub net_worth: &'static str,
    pub net_worth_fill: &'static str,
    pub income: &'static str,
    pub transfer: &'static str,
    pub allocation: [&'static str; 10],
}

impl ChartPalette {
    pub fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Light => Self {
                text: "#485c74",
                grid: "#d3deeb",
                surface: "#ffffff",
                net_worth: "#285cae",
                net_worth_fill: "rgba(60, 111, 195, 0.13)",
                income: "#14766d",
                transfer: "#7950a0",
                allocation: [
                    "#2b5ba7", "#a16a17", "#187d76", "#8a529e", "#a84f46", "#557349", "#56748c",
                    "#985479", "#6461a7", "#82623c",
                ],
            },
            Theme::Dark => Self {
                text: "#abbcd2",
                grid: "#354962",
                surface: "#182537",
                net_worth: "#8ab6ff",
                net_worth_fill: "rgba(109, 158, 240, 0.17)",
                income: "#63c8b7",
                transfer: "#d1a2ed",
                allocation: [
                    "#84adf4", "#e4b46c", "#65c3b9", "#c99adb", "#e49987", "#a8c88e", "#8aa9bf",
                    "#d497b8", "#a7a4e8", "#c6a581",
                ],
            },
        }
    }
}

/// Wrapper around a Chart.js chart instance
pub struct Chart {
    instance: JsValue,
}

impl Chart {
    /// Create a new Chart.js chart
    /// Returns None if Chart.js is not loaded
    pub fn new(ctx: &JsValue, config: &JsValue) -> Option<Self> {
        let chart_class =
            js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("WorthlyChart")).ok()?;

        // Check if Chart is actually a constructor
        if chart_class.is_undefined() || chart_class.is_null() {
            log::warn!("Chart.js not loaded - charts will not be displayed");
            return None;
        }

        let args = js_sys::Array::new();
        args.push(ctx);
        args.push(config);

        let instance = js_sys::Reflect::construct(&chart_class.into(), &args).ok()?;

        Some(Chart { instance })
    }

    /// Destroy the chart instance
    pub fn destroy(&self) {
        if let Ok(destroy_fn) = js_sys::Reflect::get(&self.instance, &JsValue::from_str("destroy"))
        {
            if let Ok(destroy_fn) = destroy_fn.dyn_into::<js_sys::Function>() {
                let _ = destroy_fn.call0(&self.instance);
            }
        }
    }
}
