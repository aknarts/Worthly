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
    let expanded = use_state(|| false);
    let toggle = use_node_ref();
    let location = use_location();
    {
        let expanded = expanded.clone();
        let destination = location.map(|location| (location.path().to_owned(), location.id()));
        use_effect_with(destination, move |_| expanded.set(false));
    }
    let toggle_menu = {
        let expanded = expanded.clone();
        Callback::from(move |_: MouseEvent| expanded.set(!*expanded))
    };
    let close_on_escape = {
        let expanded = expanded.clone();
        let toggle = toggle.clone();
        Callback::from(move |event: KeyboardEvent| {
            if *expanded && event.key() == "Escape" {
                expanded.set(false);
                if let Some(button) = toggle.cast::<web_sys::HtmlElement>() {
                    let _ = button.focus();
                }
            }
        })
    };
    html! {
        <nav class="navbar navbar-expand-lg navbar-dark bg-primary app-navbar" aria-label="Main navigation"
            onkeydown={close_on_escape}>
            <div class="container-fluid">
                <Link<Route> to={Route::Home} classes="navbar-brand">
                    {"Worthly"}
                </Link<Route>>

                <button class="navbar-toggler" type="button" ref={toggle} onclick={toggle_menu}
                        aria-controls="navbarNav" aria-expanded={expanded.to_string()}
                        aria-label="Navigation menu">
                    {"Menu"}
                </button>

                <div class={classes!("collapse", "navbar-collapse", expanded.then_some("show"))} id="navbarNav">
                    <ul class="navbar-nav app-nav-links me-auto">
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
                    <ul class="navbar-nav app-nav-session">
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
