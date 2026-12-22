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
            {"Dark mode"}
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
        <nav class="navbar navbar-expand-lg app-navbar" aria-label="Main navigation"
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
                        <NavItem to={Route::Home} label="Dashboard" current={route == Some(Route::Home)} />
                        <NavItem to={Route::Snapshots} label="Snapshots" current={route == Some(Route::Snapshots)} />
                        <NavItem to={Route::Platforms} label="Platforms" current={route == Some(Route::Platforms)} />
                        if props.backend_mode {
                            <NavItem to={Route::Earnings} label="Earnings" current={route == Some(Route::Earnings)} />
                            <NavItem to={Route::Dividends} label="Dividends" current={route == Some(Route::Dividends)} />
                        }
                    </ul>
                    <ul class="navbar-nav app-nav-session">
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

#[derive(Properties, PartialEq)]
struct NavItemProps {
    to: Route,
    label: &'static str,
    current: bool,
}

#[function_component(NavItem)]
fn nav_item(props: &NavItemProps) -> Html {
    let anchor = use_node_ref();
    {
        let anchor = anchor.clone();
        use_effect_with(props.current, move |current| {
            if let Some(element) = anchor.cast::<web_sys::Element>() {
                if *current {
                    let _ = element.set_attribute("aria-current", "page");
                } else {
                    let _ = element.remove_attribute("aria-current");
                }
            }
        });
    }
    html! {
        <li class="nav-item">
            <Link<Route> to={props.to.clone()} anchor_ref={anchor}
                classes={classes!("nav-link", props.current.then_some("active"))}>
                {props.label}
            </Link<Route>>
        </li>
    }
}
