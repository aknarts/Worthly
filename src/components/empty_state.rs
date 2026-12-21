use yew::prelude::*;
use yew_router::prelude::*;

use crate::routes::Route;

#[function_component(EmptyState)]
pub fn empty_state() -> Html {
    let navigator = use_navigator().unwrap();

    let on_add_click = {
        let navigator = navigator.clone();
        Callback::from(move |_| {
            navigator.push(&Route::Add);
        })
    };

    html! {
        <div class="container mt-5">
            <div class="row justify-content-center">
                <div class="col-md-8 text-center">
                    <div class="card shadow-sm">
                        <div class="card-body p-5">
                            <div class="mb-4">
                                <i class="bi bi-inbox display-1 text-muted"></i>
                            </div>
                            <h2 class="mb-3">{"Welcome to Worthly!"}</h2>
                            <p class="text-muted mb-4">
                                {"You don't have any portfolio snapshots yet. Start tracking your net worth by adding your first snapshot."}
                            </p>
                            <p class="text-muted mb-4">
                                {"A snapshot captures the state of your investments across different platforms at a specific point in time."}
                            </p>
                            <button
                                type="button"
                                class="btn btn-primary btn-lg"
                                onclick={on_add_click}
                            >
                                <i class="bi bi-plus-circle me-2"></i>
                                {"Add Your First Snapshot"}
                            </button>
                        </div>
                    </div>

                    <div class="mt-4">
                        <small class="text-muted">
                            <i class="bi bi-lightbulb me-1"></i>
                            {"Tip: You can track investments from multiple platforms in different currencies (CZK, USD, EUR)"}
                        </small>
                    </div>
                </div>
            </div>
        </div>
    }
}
