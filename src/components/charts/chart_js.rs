use wasm_bindgen::{JsCast, JsValue};

use crate::hooks::Theme;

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
            js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("Chart")).ok()?;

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
