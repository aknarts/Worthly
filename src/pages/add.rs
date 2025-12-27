use chrono::NaiveDate;
use std::rc::Rc;
use yew::prelude::*;
use yew_router::prelude::*;

use crate::components::{use_portfolio_context, SnapshotForm};
use crate::models::PortfolioSnapshot;
use crate::routes::Route;

// Common platform names for the dropdown
const PLATFORMS: &[&str] = &[
    "Trading 212",
    "Bitstamp",
    "Morgan Stanley",
    "Interactive Brokers",
    "Coinbase",
    "Kraken",
    "Revolut",
    "Binance",
    "eToro",
    "Degiro",
    "XTB",
    "Plus500",
    "Fidelity",
    "Portu",
    "Zonky",
    "Mintos",
    "Other",
];

#[function_component(Add)]
pub fn add() -> Html {
    let navigator = use_navigator().unwrap();
    let portfolio = use_portfolio_context();
    let error = use_state(|| None::<String>);
    let success = use_state(|| false);

    // Function to check if a date exists
    let date_exists = {
        let portfolio_handle = portfolio.handle.clone();
        Rc::new(move |date: NaiveDate, _is_editing: bool| -> bool {
            portfolio_handle.has_snapshot_for_date(date)
        }) as Rc<dyn Fn(NaiveDate, bool) -> bool>
    };

    // Handle form submission
    let on_submit = {
        let portfolio = portfolio.clone();
        let error = error.clone();
        let success = success.clone();
        let navigator = navigator.clone();

        Callback::from(move |snapshot: PortfolioSnapshot| {
            error.set(None);

            // Add snapshot using the portfolio context
            portfolio.handle.add_snapshot.emit(snapshot);

            // Check if there was an error
            if let Some(err) = &portfolio.handle.error {
                error.set(Some(err.clone()));
            } else {
                success.set(true);
                // Navigate back to home after a brief delay
                let navigator = navigator.clone();
                gloo::timers::callback::Timeout::new(500, move || {
                    navigator.push(&Route::Home);
                })
                .forget();
            }
        })
    };

    // Handle cancel
    let on_cancel = {
        let navigator = navigator.clone();
        Callback::from(move |_| {
            navigator.push(&Route::Home);
        })
    };

    // Convert platform names to Vec<String>
    let platforms: Vec<String> = PLATFORMS.iter().map(|s| s.to_string()).collect();

    html! {
        <div class="container mt-4">
            <div class="row justify-content-center">
                <div class="col-lg-10">
                    <h2 class="mb-4">{"Add New Portfolio Snapshot"}</h2>

                    // Success message
                    {if *success {
                        html! {
                            <div class="alert alert-success alert-dismissible fade show" role="alert">
                                <i class="bi bi-check-circle-fill me-2"></i>
                                {"Snapshot added successfully! Redirecting..."}
                            </div>
                        }
                    } else {
                        html! {}
                    }}

                    // Error message
                    {if let Some(err) = (*error).as_ref() {
                        html! {
                            <div class="alert alert-danger alert-dismissible fade show" role="alert">
                                <i class="bi bi-exclamation-triangle-fill me-2"></i>
                                {err}
                                <button
                                    type="button"
                                    class="btn-close"
                                    onclick={let error = error.clone(); Callback::from(move |_| error.set(None))}
                                    aria-label="Close"
                                ></button>
                            </div>
                        }
                    } else {
                        html! {}
                    }}

                    // Form
                    <SnapshotForm
                        on_submit={on_submit}
                        on_cancel={on_cancel}
                        platforms={platforms}
                        date_exists={date_exists.clone()}
                    />
                </div>
            </div>
        </div>
    }
}
