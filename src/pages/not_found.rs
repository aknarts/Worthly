use yew::prelude::*;
use yew_router::prelude::*;

use crate::routes::Route;

#[function_component(NotFound)]
pub fn not_found() -> Html {
    html! {
        <div class="container mt-5 text-center">
            <h1 class="display-1">{"404"}</h1>
            <p class="lead">{"Page not found"}</p>
            <p>{"The page you're looking for doesn't exist."}</p>
            <Link<Route> to={Route::Home} classes="btn btn-primary mt-3">
                {"Go to Dashboard"}
            </Link<Route>>
        </div>
    }
}
