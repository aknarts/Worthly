use yew::prelude::*;
use yew_router::prelude::*;

use crate::components::{Navbar, PortfolioProvider};
use crate::hooks::use_theme;
use crate::pages::{Add, Home, NotFound};
use crate::routes::Route;

#[function_component(App)]
pub fn app() -> Html {
    let (_theme, toggle_theme) = use_theme();

    html! {
        <PortfolioProvider>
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
        </PortfolioProvider>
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
        Route::Add => html! { <Add /> },
        Route::Edit { id } => html! {
            <div class="container mt-4">
                <h2>{"Edit Snapshot"}</h2>
                <p>{format!("Edit page for snapshot ID: {} (coming in Phase 6)", id)}</p>
            </div>
        },
        Route::NotFound => html! { <NotFound /> },
    }
}
