use yew_router::Routable;

/// Application routes
#[derive(Clone, Routable, PartialEq)]
pub enum Route {
    #[at("/")]
    Home,
    #[at("/platforms")]
    Platforms,
    #[at("/dividends")]
    Dividends,
    #[at("/add")]
    Add,
    #[at("/edit/:id")]
    Edit { id: String },
    #[not_found]
    #[at("/404")]
    NotFound,
}
