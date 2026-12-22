use chrono::NaiveDate;
use std::rc::Rc;
use yew::prelude::*;
use yew_router::prelude::*;

use crate::components::{use_portfolio_context, SnapshotForm};
use crate::hooks::{use_platforms, SnapshotChange};
use crate::models::PortfolioSnapshot;
use crate::routes::Route;

use super::snapshots::SnapshotSaved;

#[derive(Properties, PartialEq)]
pub struct EditProps {
    pub id: String,
}

#[function_component(Edit)]
pub fn edit(props: &EditProps) -> Html {
    let navigator = use_navigator().unwrap();
    let portfolio = use_portfolio_context();
    let platforms_handle = use_platforms();
    let error = use_state(|| None::<String>);

    // Get the snapshot to edit
    let stored_snapshot = portfolio.handle.get_snapshot(&props.id);

    // If snapshot not found, show error
    if stored_snapshot.is_none() {
        return html! {
            <div class="container mt-4">
                <h1 class="h2 mb-4">{"Snapshot not found"}</h1>
                <div class="alert alert-danger" role="alert">
                    <i class="bi bi-exclamation-triangle-fill me-2"></i>
                    {"It may have been deleted."}
                </div>
                <button
                    type="button"
                    class="btn btn-secondary"
                    onclick={Callback::from(move |_| navigator.push(&Route::Snapshots))}
                >
                    <i class="bi bi-arrow-left me-2"></i>
                    {"Back to Snapshots"}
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

    let on_submit = {
        let change = portfolio.handle.change.clone();
        let error = error.clone();
        let navigator = navigator.clone();
        let snapshot_id = snapshot_id.clone();

        Callback::from(
            move |(snapshot, complete): (PortfolioSnapshot, Callback<()>)| {
                error.set(None);
                let error = error.clone();
                let navigator = navigator.clone();
                let date = snapshot.date;
                change.emit((
                    SnapshotChange::Update(snapshot_id.clone(), snapshot),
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
    let mut platforms = platforms_handle.active_platform_names;
    for entry in &snapshot.entries {
        if !platforms.contains(&entry.platform) {
            platforms.push(entry.platform.clone());
        }
    }

    html! {
        <div class="container mt-4">
            <div class="row justify-content-center">
                <div class="col-lg-10">
                    <h1 class="h2 mb-4">{"Edit Portfolio Snapshot"}</h1>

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
                        lookup_rates={!portfolio.handle.connected_mode}
                        date_exists={date_exists.clone()}
                        all_snapshots={portfolio.handle.snapshots().iter().map(|s| s.snapshot.clone()).collect::<Vec<_>>()}
                    />
                </div>
            </div>
        </div>
    }
}
