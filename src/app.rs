use gloo::storage::{SessionStorage, Storage};
use wasm_bindgen_futures::spawn_local;
use web_sys::{HtmlElement, HtmlInputElement};
use yew::prelude::*;
use yew_router::prelude::*;

use crate::components::{
    charts::ChartLibraryProvider,
    context::backend_context::{BackendContext, BackendProvider},
    Navbar, PortfolioProvider, ThemeToggle,
};
use crate::hooks::{use_theme, Theme};
use crate::models::{Currency, UserSettings};
use crate::pages::{Add, Dividends, Earnings, Edit, Home, NotFound, Platforms, Snapshots};
use crate::routes::Route;
use crate::services::backend::{self, BackendPortfolio};
use crate::services::Storage as BrowserStorage;

const BROWSER_MODE: &str = "worthly_browser_mode";
const DISPLAY_SETTINGS: &str = "worthly_display_settings";

#[derive(Clone, PartialEq)]
enum Mode {
    Loading,
    SignIn(Option<String>),
    Local,
    Connected(BackendPortfolio),
}

#[function_component(App)]
pub fn app() -> Html {
    let (theme, toggle_theme) = use_theme();
    let mode = use_state(|| {
        if SessionStorage::get::<bool>(BROWSER_MODE).unwrap_or(false) {
            Mode::Local
        } else {
            Mode::Loading
        }
    });
    {
        let mode = mode.clone();
        use_effect_with((), move |_| {
            if *mode == Mode::Loading {
                spawn_local(async move {
                    mode.set(match backend::load().await {
                        Ok(portfolio) => Mode::Connected(portfolio),
                        Err(error) if error.signed_out() => Mode::SignIn(None),
                        Err(error) => Mode::SignIn(Some(error.message)),
                    });
                });
            }
        });
    }

    let show_sign_in = {
        let mode = mode.clone();
        Callback::from(move |_| {
            SessionStorage::delete(BROWSER_MODE);
            mode.set(Mode::SignIn(None));
        })
    };
    let content = match (*mode).clone() {
        Mode::Loading => html! { <p class="container mt-4" role="status">{"Loading Worthly…"}</p> },
        Mode::SignIn(message) => html! {
            <SignIn initial_message={message} {theme} on_toggle_theme={toggle_theme.clone()}
                on_connected={{
                    let mode = mode.clone();
                    Callback::from(move |portfolio| mode.set(Mode::Connected(portfolio)))
                }}
                on_local={{
                    let mode = mode.clone();
                    Callback::from(move |_| {
                        let _ = SessionStorage::set(BROWSER_MODE, true);
                        mode.set(Mode::Local);
                    })
                }}
            />
        },
        Mode::Local => {
            html! { <AppShell on_session_action={show_sign_in} {theme} on_toggle_theme={toggle_theme.clone()} /> }
        }
        Mode::Connected(portfolio) => html! {
            <BackendProvider initial={portfolio} on_expired={show_sign_in.clone()}>
                <AppShell on_session_action={show_sign_in} {theme} on_toggle_theme={toggle_theme} />
            </BackendProvider>
        },
    };
    html! { <BrowserRouter>{content}</BrowserRouter> }
}

#[derive(Properties, PartialEq)]
struct SignInProps {
    initial_message: Option<String>,
    theme: Theme,
    on_toggle_theme: Callback<()>,
    on_connected: Callback<BackendPortfolio>,
    on_local: Callback<()>,
}

#[function_component(SignIn)]
fn sign_in(props: &SignInProps) -> Html {
    use_effect_with((), |_| set_page_title("Sign in"));
    let username = use_node_ref();
    let password = use_node_ref();
    let error = use_state(|| props.initial_message.clone());
    let busy = use_state(|| false);
    let submit = {
        let username = username.clone();
        let password = password.clone();
        let on_connected = props.on_connected.clone();
        let error = error.clone();
        let busy = busy.clone();
        Callback::from(move |event: SubmitEvent| {
            event.prevent_default();
            if *busy {
                return;
            }
            let Some(username) = username.cast::<HtmlInputElement>() else {
                return;
            };
            let Some(password) = password.cast::<HtmlInputElement>() else {
                return;
            };
            let value = password.value();
            password.set_value("");
            let username = username.value().trim().to_owned();
            busy.set(true);
            error.set(None);
            let busy = busy.clone();
            let error = error.clone();
            let on_connected = on_connected.clone();
            spawn_local(async move {
                match backend::sign_in(username, value).await {
                    Ok(portfolio) => on_connected.emit(portfolio),
                    Err(failure) => {
                        busy.set(false);
                        error.set(Some(failure.message));
                    }
                }
            });
        })
    };
    let local = {
        let on_local = props.on_local.clone();
        Callback::from(move |_| on_local.emit(()))
    };

    html! {
        <main class="container mt-5">
            <div class="row justify-content-center">
                <div class="col-sm-8 col-md-6 col-lg-4">
                    <div class="d-flex flex-wrap justify-content-between align-items-start gap-2">
                        <h1>{"Sign in to Worthly"}</h1>
                        <ThemeToggle theme={props.theme} on_toggle={props.on_toggle_theme.clone()}
                            classes={classes!("btn", "btn-sm", "btn-outline-secondary")} />
                    </div>
                    {error.as_ref().map(|message| html! {
                        <div class="alert alert-danger" role="alert">{message}</div>
                    }).unwrap_or_default()}
                    <form onsubmit={submit}>
                        <fieldset disabled={*busy}>
                            <label for="username" class="form-label">{"Username"}</label>
                            <input id="username" ref={username} class="form-control mb-3"
                                autocomplete="username" required={true} maxlength="191" />
                            <label for="password" class="form-label">{"Password"}</label>
                            <input id="password" ref={password} class="form-control mb-3"
                                type="password" autocomplete="current-password" required={true} />
                            <div class="d-flex flex-wrap gap-2">
                                <button type="submit" class="btn btn-primary">
                                    {if *busy { "Signing in…" } else { "Sign in" }}
                                </button>
                                <button type="button" class="btn btn-link" onclick={local}>{"Use browser storage"}</button>
                            </div>
                        </fieldset>
                    </form>
                </div>
            </div>
        </main>
    }
}

#[derive(Properties, PartialEq)]
struct AppShellProps {
    on_session_action: Callback<()>,
    theme: Theme,
    on_toggle_theme: Callback<()>,
}

#[function_component(AppShell)]
fn app_shell(props: &AppShellProps) -> Html {
    let route = use_route::<Route>().unwrap_or(Route::NotFound);
    let settings =
        use_state(|| BrowserStorage::get::<UserSettings>(DISPLAY_SETTINGS).unwrap_or_default());
    let currency = settings.display_currency;
    let on_currency_change = Callback::from(move |currency| {
        let next = UserSettings::with_currency(currency);
        let _ = BrowserStorage::set(DISPLAY_SETTINGS, &next);
        settings.set(next);
    });
    let main = use_node_ref();
    let previous_route = use_mut_ref(|| None::<Route>);
    {
        let main = main.clone();
        use_effect_with(route.clone(), move |route| {
            set_page_title(route.title());
            if previous_route.borrow_mut().replace(route.clone()).is_some() {
                if let Some(main) = main.cast::<HtmlElement>() {
                    let _ = main.focus();
                }
            }
        });
    }
    let skip_to_main = {
        let main = main.clone();
        Callback::from(move |event: MouseEvent| {
            event.prevent_default();
            if let Some(main) = main.cast::<HtmlElement>() {
                let _ = main.focus();
            }
        })
    };
    let backend_context = use_context::<BackendContext>();
    let error = use_state(|| None::<String>);
    let (status, action) = match &backend_context {
        Some(backend) if backend.connected => ("Connected to MySQL", "Sign out"),
        Some(_) => ("Server unavailable", "Sign out"),
        None => ("Browser storage", "Sign in"),
    };
    let backend_mode = backend_context.is_some();
    let on_session_action = {
        let on_session_action = props.on_session_action.clone();
        let error = error.clone();
        Callback::from(move |_: MouseEvent| {
            if backend_mode {
                let on_session_action = on_session_action.clone();
                let error = error.clone();
                spawn_local(async move {
                    match backend::sign_out().await {
                        Ok(()) => on_session_action.emit(()),
                        Err(failure) => error.set(Some(failure.message)),
                    }
                });
            } else {
                on_session_action.emit(());
            }
        })
    };
    let theme = props.theme;
    html! {
        <PortfolioProvider>
            <div class="d-flex flex-column min-vh-100">
                <a class="visually-hidden-focusable app-skip-link" href="#main-content" onclick={skip_to_main}>
                    {"Skip to main content"}
                </a>
                <Navbar theme={props.theme} on_toggle_theme={props.on_toggle_theme.clone()} {status} {action} {backend_mode} {on_session_action} />
                <main id="main-content" tabindex="-1" ref={main} class="flex-grow-1">
                    {error.as_ref().map(|message| html! {
                        <div class="container mt-3"><p class="alert alert-danger" role="alert">{message}</p></div>
                    }).unwrap_or_default()}
                    {switch(route, theme, currency, on_currency_change)}
                </main>
                <footer class="app-footer text-center text-muted">
                    <div class="container">
                        <small>{"Worthly © 2025 | Built with Rust + Yew"}</small>
                    </div>
                </footer>
            </div>
        </PortfolioProvider>
    }
}

fn set_page_title(title: &str) {
    if let Some(document) = web_sys::window().and_then(|window| window.document()) {
        document.set_title(&format!("{title} | Worthly"));
    }
}

fn switch(
    routes: Route,
    theme: Theme,
    currency: Currency,
    on_currency_change: Callback<Currency>,
) -> Html {
    match routes {
        Route::Home => {
            html! { <ChartLibraryProvider><Home {theme} {currency} {on_currency_change} /></ChartLibraryProvider> }
        }
        Route::Snapshots => html! { <Snapshots {currency} /> },
        Route::Platforms => html! { <Platforms /> },
        Route::Dividends => html! { <Dividends /> },
        Route::Earnings => html! { <Earnings /> },
        Route::Add => html! { <Add /> },
        Route::Edit { id } => {
            let key = id.clone();
            html! { <Edit {key} {id} /> }
        }
        Route::NotFound => html! { <NotFound /> },
    }
}
