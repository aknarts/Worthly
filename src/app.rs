use yew::prelude::*;
use yew_router::prelude::*;

use crate::components::Navbar;
use crate::hooks::use_theme;
use crate::pages::{Home, NotFound};
use crate::routes::Route;

#[function_component(App)]
pub fn app() -> Html {
    let (_theme, toggle_theme) = use_theme();

    html! {
        <BrowserRouter>
            <div class="d-flex flex-column min-vh-100">
                <Navbar on_toggle_theme={toggle_theme} />
                <main class="flex-grow-1">
                    <Switch<Route> render={switch} />
                </main>
                <footer class="app-footer text-center text-muted">
                    <div class="container">
                        <small>{"Worthly © 2025 | Built with Rust + Yew"}</small>
                    </div>
                </footer>
            </div>
        </BrowserRouter>
    }
}

fn switch(routes: Route) -> Html {
    match routes {
        Route::Home => html! { <Home /> },
        Route::Platforms => html! {
            <div class="container mt-4">
                <h2>{"Platforms"}</h2>
                <p>{"Platform management coming soon..."}</p>
            </div>
        },
        Route::Add => html! {
            <div class="container mt-4">
                <h2>{"Add Entry"}</h2>
                <p>{"Data entry form coming soon..."}</p>
            </div>
        },
        Route::NotFound => html! { <NotFound /> },
    }
}
