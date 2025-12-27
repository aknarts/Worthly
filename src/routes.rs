use yew_router::Routable;

/// Application routes
#[derive(Clone, Routable, PartialEq)]
pub enum Route {
    #[at("/")]
    Home,
    #[at("/platforms")]
    Platforms,
    #[at("/add")]
    Add,
    #[not_found]
    #[at("/404")]
    NotFound,
}
