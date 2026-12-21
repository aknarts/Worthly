use wasm_bindgen::{JsCast, JsValue};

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
