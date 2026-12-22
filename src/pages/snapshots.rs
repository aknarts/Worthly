use yew::prelude::*;
use yew_router::prelude::*;

use crate::components::use_portfolio_context;
use crate::hooks::SnapshotChange;
use crate::models::Currency;
use crate::routes::Route;
use crate::utils::{format_date_locale, DashboardStats};

#[function_component(Snapshots)]
pub fn snapshots() -> Html {
    let portfolio = use_portfolio_context();
    let error = use_state(|| None::<String>);
    let change = portfolio.handle.change.clone();
    let snapshots = portfolio.handle.snapshots();

    html! {
        <section class="container py-4">
            <div class="d-flex flex-wrap justify-content-between align-items-center gap-2 mb-4">
                <h1 class="mb-0" id="snapshots-heading">{"Snapshots"}</h1>
                <Link<Route> to={Route::Add} classes="btn btn-primary">{"Add snapshot"}</Link<Route>>
            </div>
            if let Some(error) = error.as_ref().or(portfolio.handle.error.as_ref()) {
                <p class="alert alert-danger" role="alert">{error}</p>
            }
            if snapshots.is_empty() {
                <p class="text-body-secondary">{"Save a snapshot to start tracking your portfolio."}</p>
            } else {
                <div class="table-responsive" role="region" aria-labelledby="snapshots-heading" tabindex="0">
                    <table class="table table-hover align-middle">
                        <thead>
                            <tr>
                                <th scope="col">{"Date"}</th>
                                <th scope="col" class="text-end">{"Platforms"}</th>
                                <th scope="col" class="text-end">{"Total value (CZK)"}</th>
                                <th scope="col" class="text-end">{"Actions"}</th>
                            </tr>
                        </thead>
                        <tbody>
                            {for snapshots.iter().map(|stored| {
                                let snapshot = &stored.snapshot;
                                let date = format_date_locale(snapshot.date);
                                let total = snapshot.total_value_in_currency(Currency::CZK)
                                    .map(DashboardStats::format_decimal)
                                    .unwrap_or_else(|| "Unavailable".into());
                                let delete = {
                                    let error = error.clone();
                                    let change = change.clone();
                                    let id = stored.id.clone();
                                    let date = date.clone();
                                    Callback::from(move |_: MouseEvent| {
                                        if gloo::dialogs::confirm(&format!("Delete the snapshot dated {date}?")) {
                                            error.set(None);
                                            let error = error.clone();
                                            change.emit((SnapshotChange::Delete(id.clone()), Callback::from(move |result: Result<(), String>| {
                                                error.set(result.err());
                                            })));
                                        }
                                    })
                                };
                                html! {
                                    <tr key={stored.id.clone()}>
                                        <th scope="row" class="text-nowrap">{date}</th>
                                        <td class="amount">{snapshot.platform_count()}</td>
                                        <td class="amount text-nowrap">{total}</td>
                                        <td class="text-end text-nowrap">
                                            <Link<Route> to={Route::Edit { id: stored.id.clone() }}
                                                classes="btn btn-sm btn-outline-primary me-2">{"Edit"}</Link<Route>>
                                            <button type="button" class="btn btn-sm btn-outline-danger"
                                                onclick={delete}>{"Delete"}</button>
                                        </td>
                                    </tr>
                                }
                            })}
                        </tbody>
                    </table>
                </div>
            }
        </section>
    }
}
