use chrono::NaiveDate;
use std::rc::Rc;
use yew::prelude::*;
use yew_router::prelude::*;

use crate::components::{use_portfolio_context, SnapshotForm};
use crate::hooks::{use_platforms, SnapshotChange};
use crate::models::PortfolioSnapshot;
use crate::routes::Route;

use super::snapshots::SnapshotSaved;

#[function_component(Add)]
pub fn add() -> Html {
    let navigator = use_navigator().unwrap();
    let portfolio = use_portfolio_context();
    let platforms_handle = use_platforms();
    let error = use_state(|| None::<String>);

    // Function to check if a date exists
    let date_exists = {
        let portfolio_handle = portfolio.handle.clone();
        Rc::new(move |date: NaiveDate, _is_editing: bool| -> bool {
            portfolio_handle.has_snapshot_for_date(date)
        }) as Rc<dyn Fn(NaiveDate, bool) -> bool>
    };

    let on_submit = {
        let change = portfolio.handle.change.clone();
        let error = error.clone();
        let navigator = navigator.clone();

        Callback::from(
            move |(snapshot, complete): (PortfolioSnapshot, Callback<()>)| {
                error.set(None);
                let error = error.clone();
                let navigator = navigator.clone();
                let date = snapshot.date;
                change.emit((
                    SnapshotChange::Add(snapshot),
                    Callback::from(move |result| match result {
                        Ok(()) => SnapshotSaved::navigate(&navigator, date),
                        Err(message) => {
                            error.set(Some(message));
                            complete.emit(());
                        }
                    }),
                ));
            },
        )
    };

    // Handle cancel
    let on_cancel = {
        let navigator = navigator.clone();
        Callback::from(move |_| {
            navigator.push(&Route::Snapshots);
        })
    };

    // Get active platform names from the hook
    let platforms = platforms_handle.active_platform_names;

    html! {
        <div class="container mt-4">
            <div class="row justify-content-center">
                <div class="col-lg-10">
                    <h1 class="h2 mb-4">{"Add New Portfolio Snapshot"}</h1>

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

                    {if platforms.is_empty() {
                        html! {
                            <p>{"Add an active platform on the "}<Link<Route> to={Route::Platforms}>{"Platforms"}</Link<Route>>
                                {" page before saving a snapshot."}</p>
                        }
                    } else {
                        html! {
                            <SnapshotForm
                                on_submit={on_submit}
                                on_cancel={on_cancel}
                                platforms={platforms}
                                lookup_rates={!portfolio.handle.connected_mode}
                                date_exists={date_exists.clone()}
                                all_snapshots={portfolio.handle.snapshots().iter().map(|s| s.snapshot.clone()).collect::<Vec<_>>()}
                            />
                        }
                    }}
                </div>
            </div>
        </div>
    }
}
