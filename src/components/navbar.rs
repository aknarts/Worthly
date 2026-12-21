use yew::prelude::*;
use yew_router::prelude::*;

use crate::{hooks::Theme, routes::Route};

#[derive(Properties, PartialEq)]
pub struct ThemeToggleProps {
    pub theme: Theme,
    pub on_toggle: Callback<()>,
    pub classes: Classes,
}

#[function_component(ThemeToggle)]
pub fn theme_toggle(props: &ThemeToggleProps) -> Html {
    let dark = props.theme == Theme::Dark;
    let onclick = props.on_toggle.reform(|_: MouseEvent| ());
    html! {
        <button type="button" class={props.classes.clone()} {onclick}
            aria-label="Dark mode" aria-pressed={if dark { "true" } else { "false" }}
            title={if dark { "Switch to light mode" } else { "Switch to dark mode" }}>
            {if dark { "☀️" } else { "🌙" }}
        </button>
    }
}

#[derive(Properties, PartialEq)]
pub struct NavbarProps {
    pub theme: Theme,
    pub on_toggle_theme: Callback<()>,
    pub status: &'static str,
    pub backend_mode: bool,
    pub action: &'static str,
    pub on_session_action: Callback<MouseEvent>,
}

#[function_component(Navbar)]
pub fn navbar(props: &NavbarProps) -> Html {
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
                            <Link<Route> to={Route::Snapshots} classes="nav-link">
                                {"Snapshots"}
                            </Link<Route>>
                        </li>
                        <li class="nav-item">
                            <Link<Route> to={Route::Platforms} classes="nav-link">
                                {"Platforms"}
                            </Link<Route>>
                        </li>
                        if props.backend_mode {
                            <li class="nav-item">
                                <Link<Route> to={Route::Earnings} classes="nav-link">
                                    {"Earnings"}
                                </Link<Route>>
                            </li>
                            <li class="nav-item">
                                <Link<Route> to={Route::Dividends} classes="nav-link">
                                    {"Dividends"}
                                </Link<Route>>
                            </li>
                        }
                    </ul>
                    <ul class="navbar-nav">
                        <li class="nav-item">
                            <ThemeToggle theme={props.theme} on_toggle={props.on_toggle_theme.clone()}
                                classes={classes!("btn", "btn-sm", "btn-outline-light", "me-2")} />
                        </li>
                        <li class="nav-item">
                            <span class="nav-link text-light" role="status">
                                <small>{props.status}</small>
                            </span>
                        </li>
                        <li class="nav-item">
                            <button type="button" class="btn btn-sm btn-outline-light" onclick={props.on_session_action.clone()}>
                                {props.action}
                            </button>
                        </li>
                    </ul>
                </div>
            </div>
        </nav>
    }
}
