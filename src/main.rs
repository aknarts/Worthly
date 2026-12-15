mod app;
mod components;
#[path = "../shared/ecb_rates.rs"]
mod ecb_rates;
mod hooks;
mod models;
mod pages;
mod routes;
mod services;
mod utils;

use app::App;

fn main() {
    // Set up panic hook for better error messages in browser console
    console_error_panic_hook::set_once();

    // Initialize logging
    wasm_logger::init(wasm_logger::Config::default());

    log::info!("Starting Worthly application");

    // Mount the App component
    yew::Renderer::<App>::new().render();
}
