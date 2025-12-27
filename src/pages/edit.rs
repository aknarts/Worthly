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

#[derive(Properties, PartialEq)]
pub struct EditProps {
    pub id: String,
}

#[function_component(Edit)]
pub fn edit(props: &EditProps) -> Html {
    let navigator = use_navigator().unwrap();
    let portfolio = use_portfolio_context();
    let error = use_state(|| None::<String>);
    let success = use_state(|| false);

    // Get the snapshot to edit
    let stored_snapshot = portfolio.handle.get_snapshot(&props.id);

    // If snapshot not found, show error
    if stored_snapshot.is_none() {
        return html! {
            <div class="container mt-4">
                <div class="alert alert-danger">
                    <i class="bi bi-exclamation-triangle-fill me-2"></i>
                    {"Snapshot not found. It may have been deleted."}
                </div>
                <button
                    type="button"
                    class="btn btn-secondary"
                    onclick={Callback::from(move |_| navigator.push(&Route::Home))}
                >
                    <i class="bi bi-arrow-left me-2"></i>
                    {"Back to Dashboard"}
                </button>
            </div>
        };
    }

    let snapshot = stored_snapshot.unwrap().snapshot.clone();
    let snapshot_id = props.id.clone();

    // Function to check if a date exists (excluding current snapshot)
    let date_exists = {
        let portfolio_handle = portfolio.handle.clone();
        let current_id = snapshot_id.clone();
        Rc::new(move |date: NaiveDate, _is_editing: bool| -> bool {
            // Check if date exists for any snapshot OTHER than the one we're editing
            portfolio_handle
                .get_snapshot_by_date(date)
                .map(|s| s.id != current_id)
                .unwrap_or(false)
        }) as Rc<dyn Fn(NaiveDate, bool) -> bool>
    };

    // Handle form submission
    let on_submit = {
        let portfolio = portfolio.clone();
        let error = error.clone();
        let success = success.clone();
        let navigator = navigator.clone();
        let snapshot_id = snapshot_id.clone();

        Callback::from(move |updated_snapshot: PortfolioSnapshot| {
            error.set(None);

            // Update snapshot using the portfolio context
            portfolio
                .handle
                .update_snapshot
                .emit((snapshot_id.clone(), updated_snapshot));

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
                    <h2 class="mb-4">{"Edit Portfolio Snapshot"}</h2>

                    // Success message
                    {if *success {
                        html! {
                            <div class="alert alert-success alert-dismissible fade show" role="alert">
                                <i class="bi bi-check-circle-fill me-2"></i>
                                {"Snapshot updated successfully! Redirecting..."}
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
                        snapshot={Some(snapshot)}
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
