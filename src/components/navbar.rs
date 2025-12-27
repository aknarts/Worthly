use yew::prelude::*;
use yew_router::prelude::*;

use crate::routes::Route;

#[derive(Properties, PartialEq)]
pub struct NavbarProps {
    pub on_toggle_theme: Callback<()>,
}

#[function_component(Navbar)]
pub fn navbar(props: &NavbarProps) -> Html {
    let toggle_theme = {
        let callback = props.on_toggle_theme.clone();
        Callback::from(move |e: MouseEvent| {
            e.prevent_default();
            callback.emit(());
        })
    };

    html! {
        <nav class="navbar navbar-expand-lg navbar-dark bg-primary">
            <div class="container-fluid">
                <Link<Route> to={Route::Home} classes="navbar-brand">
                    {"Worthly"}
                </Link<Route>>

                <button class="navbar-toggler" type="button" data-bs-toggle="collapse"
                        data-bs-target="#navbarNav" aria-controls="navbarNav"
                        aria-expanded="false" aria-label="Toggle navigation">
                    <span class="navbar-toggler-icon"></span>
                </button>

                <div class="collapse navbar-collapse" id="navbarNav">
                    <ul class="navbar-nav me-auto">
                        <li class="nav-item">
                            <Link<Route> to={Route::Home} classes="nav-link">
                                {"Dashboard"}
                            </Link<Route>>
                        </li>
                        <li class="nav-item">
                            <Link<Route> to={Route::Platforms} classes="nav-link">
                                {"Platforms"}
                            </Link<Route>>
                        </li>
                        <li class="nav-item">
                            <Link<Route> to={Route::Add} classes="nav-link">
                                {"Add Entry"}
                            </Link<Route>>
                        </li>
                    </ul>
                    <ul class="navbar-nav">
                        <li class="nav-item">
                            <button
                                class="btn btn-sm btn-outline-light me-2"
                                onclick={toggle_theme}
                                title="Toggle dark mode"
                            >
                                {"🌙"}
                            </button>
                        </li>
                        <li class="nav-item">
                            <span class="nav-link text-light">
                                <small>{"Not connected"}</small>
                            </span>
                        </li>
                    </ul>
                </div>
            </div>
        </nav>
    }
}
