use web_sys::Element;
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
    let route = use_route::<Route>();
    let current_link = use_node_ref();
    // The router's Link component doesn't forward aria-current to its anchor.
    {
        let current_link = current_link.clone();
        use_effect_with(route.clone(), move |_| {
            let link = current_link.cast::<Element>();
            if let Some(link) = &link {
                let _ = link.set_attribute("aria-current", "page");
            }
            move || {
                if let Some(link) = &link {
                    let _ = link.remove_attribute("aria-current");
                }
            }
        });
    }
    let nav_link = |to: Route, label: &'static str| {
        let anchor_ref = (route.as_ref() == Some(&to)).then(|| current_link.clone());
        html! {
            <li class="nav-item">
                <Link<Route> {to} classes="nav-link" anchor_ref={anchor_ref.unwrap_or_default()}>
                    {label}
                </Link<Route>>
            </li>
        }
    };

    html! {
        <nav class="navbar navbar-expand-lg app-navbar">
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
                        {nav_link(Route::Home, "Dashboard")}
                        {nav_link(Route::Snapshots, "Snapshots")}
                        {nav_link(Route::Platforms, "Platforms")}
                        if props.backend_mode {
                            {nav_link(Route::Earnings, "Earnings")}
                            {nav_link(Route::Dividends, "Dividends")}
                        }
                    </ul>
                    <ul class="navbar-nav">
                        <li class="nav-item">
                            <ThemeToggle theme={props.theme} on_toggle={props.on_toggle_theme.clone()}
                                classes={classes!("btn", "btn-sm", "btn-outline-secondary", "me-2")} />
                        </li>
                        <li class="nav-item">
                            <span class="nav-link text-body-secondary" role="status">
                                <small>{props.status}</small>
                            </span>
                        </li>
                        <li class="nav-item">
                            <button type="button" class="btn btn-sm btn-outline-secondary" onclick={props.on_session_action.clone()}>
                                {props.action}
                            </button>
                        </li>
                    </ul>
                </div>
            </div>
        </nav>
    }
}
