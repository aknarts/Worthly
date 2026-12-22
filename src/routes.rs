use yew_router::Routable;

/// Application routes
#[derive(Clone, Routable, PartialEq)]
pub enum Route {
    #[at("/")]
    Home,
    #[at("/snapshots")]
    Snapshots,
    #[at("/platforms")]
    Platforms,
    #[at("/dividends")]
    Dividends,
    #[at("/earnings")]
    Earnings,
    #[at("/add")]
    Add,
    #[at("/edit/:id")]
    Edit { id: String },
    #[not_found]
    #[at("/404")]
    NotFound,
}

impl Route {
    pub fn title(&self) -> &'static str {
        match self {
            Self::Home => "Dashboard",
            Self::Snapshots => "Snapshots",
            Self::Platforms => "Platform Management",
            Self::Dividends => "Dividends",
            Self::Earnings => "Earnings",
            Self::Add => "Add New Portfolio Snapshot",
            Self::Edit { .. } => "Edit Portfolio Snapshot",
            Self::NotFound => "Page not found",
        }
    }
}
