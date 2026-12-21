use gloo::storage::{LocalStorage, Storage};
use web_sys::window;
use yew::prelude::*;

const THEME_KEY: &str = "worthly_theme";

/// Theme options
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Theme {
    Light,
    Dark,
}

impl Theme {
    pub fn as_str(&self) -> &'static str {
        match self {
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "dark" => Theme::Dark,
            _ => Theme::Light,
        }
    }

    pub fn toggle(&self) -> Self {
        match self {
            Theme::Light => Theme::Dark,
            Theme::Dark => Theme::Light,
        }
    }
}

/// Hook to manage theme state
#[hook]
pub fn use_theme() -> (Theme, Callback<()>) {
    let theme = use_state(|| {
        LocalStorage::get::<String>(THEME_KEY)
            .ok()
            .map(|value| Theme::from_str(&value))
            .unwrap_or(Theme::Light)
    });

    use_effect_with(*theme, |theme| {
        if let Some(html) = window()
            .and_then(|window| window.document())
            .and_then(|document| document.document_element())
        {
            let _ = html.set_attribute("data-bs-theme", theme.as_str());
        }
    });

    let toggle_theme = {
        let theme = theme.clone();
        Callback::from(move |_| {
            let new_theme = (*theme).toggle();
            // Save to localStorage
            let _ = LocalStorage::set(THEME_KEY, new_theme.as_str());
            theme.set(new_theme);
        })
    };

    (*theme, toggle_theme)
}
