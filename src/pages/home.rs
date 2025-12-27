use yew::prelude::*;
use yew_router::prelude::*;

use crate::components::{use_portfolio_context, AllocationChart, EmptyState, NetWorthChart};
use crate::models::{Currency, StoredSnapshot};
use crate::routes::Route;
use crate::utils::{format_date_locale, DashboardStats};

#[derive(Clone, Copy, PartialEq)]
enum SortColumn {
    Platform,
    Invested,
    CurrentValue,
    GainLoss,
    ReturnPercent,
}

#[derive(Clone, Copy, PartialEq)]
enum SortDirection {
    Asc,
    Desc,
}

impl SortDirection {
    fn toggle(&self) -> Self {
        match self {
            SortDirection::Asc => SortDirection::Desc,
            SortDirection::Desc => SortDirection::Asc,
        }
    }
}

#[function_component(Home)]
pub fn home() -> Html {
    let portfolio = use_portfolio_context();
    let navigator = use_navigator().unwrap();

    // Check if portfolio is empty
    if portfolio.handle.is_empty() {
        return html! { <EmptyState /> };
    }

    // Get latest and previous snapshots
    let current_snapshot = portfolio
        .handle
        .latest_snapshot()
        .map(|s| &s.snapshot)
        .unwrap();

    // Get second latest for comparison (or use latest if only one exists)
    let snapshots = portfolio.handle.snapshots();
    let previous_snapshot = if snapshots.len() > 1 {
        &snapshots[1].snapshot
    } else {
        current_snapshot
    };

    // Use user's preferred currency (for now, default to CZK)
    let currency = Currency::CZK;

    // Calculate stats
    let stats = DashboardStats::calculate(current_snapshot, previous_snapshot, currency);

    // Sorting state - default to current value descending
    let sort_column = use_state(|| SortColumn::CurrentValue);
    let sort_direction = use_state(|| SortDirection::Desc);

    // Sort entries (convert to display currency for comparison)
    let mut sorted_entries = current_snapshot.entries.clone();
    let col = *sort_column;
    let dir = *sort_direction;
    let rates = &current_snapshot.exchange_rates;

    sorted_entries.sort_by(|a, b| {
        let cmp = match col {
            SortColumn::Platform => a.platform.cmp(&b.platform),
            SortColumn::Invested => {
                let a_val = a
                    .invested_in_currency(currency, rates)
                    .unwrap_or(rust_decimal::Decimal::ZERO);
                let b_val = b
                    .invested_in_currency(currency, rates)
                    .unwrap_or(rust_decimal::Decimal::ZERO);
                a_val.cmp(&b_val)
            }
            SortColumn::CurrentValue => {
                let a_val = a
                    .current_value_in_currency(currency, rates)
                    .unwrap_or(rust_decimal::Decimal::ZERO);
                let b_val = b
                    .current_value_in_currency(currency, rates)
                    .unwrap_or(rust_decimal::Decimal::ZERO);
                a_val.cmp(&b_val)
            }
            SortColumn::GainLoss => {
                let a_gain = a.profit_loss();
                let b_gain = b.profit_loss();
                a_gain.cmp(&b_gain)
            }
            SortColumn::ReturnPercent => a.profit_loss_percent().cmp(&b.profit_loss_percent()),
        };

        match dir {
            SortDirection::Asc => cmp,
            SortDirection::Desc => cmp.reverse(),
        }
    });

    // Click handlers for column headers
    let on_sort = {
        let sort_column = sort_column.clone();
        let sort_direction = sort_direction.clone();
        move |column: SortColumn| {
            let sort_column = sort_column.clone();
            let sort_direction = sort_direction.clone();
            Callback::from(move |_| {
                if *sort_column == column {
                    sort_direction.set((*sort_direction).toggle());
                } else {
                    sort_column.set(column);
                    sort_direction.set(SortDirection::Desc);
                }
            })
        }
    };

    // Determine change classes (gain/loss)
    let monthly_change_class = if stats.monthly_change >= rust_decimal::Decimal::ZERO {
        "gain"
    } else {
        "loss"
    };
    let ytd_change_class = if stats.ytd_change >= rust_decimal::Decimal::ZERO {
        "gain"
    } else {
        "loss"
    };

    // Add snapshot button click handler
    let on_add_click = {
        let navigator = navigator.clone();
        Callback::from(move |_| {
            navigator.push(&Route::Add);
        })
    };

    // Delete snapshot handler
    let on_delete = {
        let portfolio = portfolio.clone();
        Callback::from(move |id: String| {
            if gloo::dialogs::confirm(&format!(
                "Are you sure you want to delete this snapshot? This action cannot be undone."
            )) {
                portfolio.handle.delete_snapshot.emit(id);
            }
        })
    };

    // Edit snapshot handler
    let on_edit = {
        let navigator = navigator.clone();
        Callback::from(move |id: String| {
            navigator.push(&Route::Edit { id });
        })
    };

    html! {
        <div class="container mt-4">
            <div class="d-flex justify-content-between align-items-center mb-4">
                <h1 class="mb-0">{"Dashboard"}</h1>
                <button
                    type="button"
                    class="btn btn-primary"
                    onclick={on_add_click}
                >
                    <i class="bi bi-plus-circle me-2"></i>
                    {"Add Snapshot"}
                </button>
            </div>

            // Error message
            {if let Some(error) = &portfolio.handle.error {
                html! {
                    <div class="alert alert-danger alert-dismissible fade show mb-4" role="alert">
                        <i class="bi bi-exclamation-triangle-fill me-2"></i>
                        {error}
                        <button
                            type="button"
                            class="btn-close"
                            data-bs-dismiss="alert"
                            aria-label="Close"
                        ></button>
                    </div>
                }
            } else {
                html! {}
            }}

            // Summary cards
            <div class="row g-3 mb-4">
                <div class="col-md-4">
                    <div class="card summary-card">
                        <div class="card-body">
                            <h5 class="card-title">{"Total Net Worth"}</h5>
                            <p class="card-value amount">{stats.format_currency(stats.current_value)}</p>
                            <small class="text-muted">{format!("As of {}", format_date_locale(current_snapshot.date))}</small>
                        </div>
                    </div>
                </div>
                <div class="col-md-4">
                    <div class="card summary-card">
                        <div class="card-body">
                            <h5 class="card-title">{"Monthly Change"}</h5>
                            <p class={classes!("card-value", "amount", monthly_change_class)}>
                                {stats.format_currency(stats.monthly_change)}
                            </p>
                            <small class="text-muted">
                                {format!("{} vs last month", DashboardStats::format_percent(stats.monthly_change_percent))}
                            </small>
                        </div>
                    </div>
                </div>
                <div class="col-md-4">
                    <div class="card summary-card">
                        <div class="card-body">
                            <h5 class="card-title">{"Total Gain/Loss"}</h5>
                            <p class={classes!("card-value", "amount", ytd_change_class)}>
                                {stats.format_currency(stats.total_gain_loss)}
                            </p>
                            <small class="text-muted">
                                {format!("{} return", DashboardStats::format_percent(stats.total_gain_loss_percent))}
                            </small>
                        </div>
                    </div>
                </div>
            </div>

            // Recent Snapshots list
            <div class="card mb-4">
                <div class="card-header">
                    <h5 class="mb-0">{"Recent Snapshots"}</h5>
                </div>
                <div class="card-body">
                    <div class="table-responsive">
                        <table class="table table-hover">
                            <thead>
                                <tr>
                                    <th>{"Date"}</th>
                                    <th class="amount">{"Platforms"}</th>
                                    <th class="amount">{"Total Value"}</th>
                                    <th class="text-end">{"Actions"}</th>
                                </tr>
                            </thead>
                            <tbody>
                                {for portfolio.handle.snapshots().iter().map(|stored| {
                                    let snapshot = &stored.snapshot;
                                    let snapshot_id = stored.id.clone();
                                    let total = snapshot.total_value_in_currency(currency)
                                        .unwrap_or(rust_decimal::Decimal::ZERO);

                                    let on_edit_click = {
                                        let on_edit = on_edit.clone();
                                        let id = snapshot_id.clone();
                                        Callback::from(move |_| {
                                            on_edit.emit(id.clone());
                                        })
                                    };

                                    let on_delete_click = {
                                        let on_delete = on_delete.clone();
                                        let id = snapshot_id.clone();
                                        Callback::from(move |_| {
                                            on_delete.emit(id.clone());
                                        })
                                    };

                                    html! {
                                        <tr>
                                            <td><strong>{format_date_locale(snapshot.date)}</strong></td>
                                            <td class="amount">{snapshot.platform_count()}</td>
                                            <td class="amount">{DashboardStats::format_currency(&stats, total)}</td>
                                            <td class="text-end">
                                                <div class="btn-group btn-group-sm" role="group">
                                                    <button
                                                        type="button"
                                                        class="btn btn-outline-primary"
                                                        onclick={on_edit_click}
                                                        title="Edit snapshot"
                                                    >
                                                        <i class="bi bi-pencil"></i>
                                                    </button>
                                                    <button
                                                        type="button"
                                                        class="btn btn-outline-danger"
                                                        onclick={on_delete_click}
                                                        title="Delete snapshot"
                                                    >
                                                        <i class="bi bi-trash"></i>
                                                    </button>
                                                </div>
                                            </td>
                                        </tr>
                                    }
                                })}
                            </tbody>
                        </table>
                    </div>
                </div>
            </div>

            // Charts
            <div class="row g-3 mb-4">
                <div class="col-lg-8">
                    <div class="card">
                        <div class="card-header">
                            <h5 class="mb-0">{"Net Worth Over Time"}</h5>
                        </div>
                        <div class="card-body">
                            <NetWorthChart
                                snapshots={portfolio.handle.snapshots().into_iter().cloned().collect::<Vec<StoredSnapshot>>()}
                                currency={currency}
                            />
                        </div>
                    </div>
                </div>
                <div class="col-lg-4">
                    <div class="card">
                        <div class="card-header">
                            <h5 class="mb-0">{"Platform Allocation"}</h5>
                        </div>
                        <div class="card-body">
                            <AllocationChart
                                snapshot={current_snapshot.clone()}
                                currency={currency}
                            />
                        </div>
                    </div>
                </div>
            </div>

            // Platform breakdown
            <div class="card">
                <div class="card-header">
                    <h5 class="mb-0">{"Platform Breakdown"}</h5>
                </div>
                <div class="card-body">
                    <div class="table-responsive">
                        <table class="table table-hover platform-table">
                            <thead>
                                <tr>
                                    <th
                                        class={classes!(
                                            "sortable",
                                            (*sort_column == SortColumn::Platform).then(|| match *sort_direction {
                                                SortDirection::Asc => "sort-asc",
                                                SortDirection::Desc => "sort-desc",
                                            })
                                        )}
                                        onclick={on_sort(SortColumn::Platform)}
                                    >
                                        {"Platform"}
                                    </th>
                                    <th
                                        class={classes!(
                                            "amount",
                                            "sortable",
                                            (*sort_column == SortColumn::Invested).then(|| match *sort_direction {
                                                SortDirection::Asc => "sort-asc",
                                                SortDirection::Desc => "sort-desc",
                                            })
                                        )}
                                        onclick={on_sort(SortColumn::Invested)}
                                    >
                                        {"Invested"}
                                    </th>
                                    <th
                                        class={classes!(
                                            "amount",
                                            "sortable",
                                            (*sort_column == SortColumn::CurrentValue).then(|| match *sort_direction {
                                                SortDirection::Asc => "sort-asc",
                                                SortDirection::Desc => "sort-desc",
                                            })
                                        )}
                                        onclick={on_sort(SortColumn::CurrentValue)}
                                    >
                                        {"Current Value"}
                                    </th>
                                    <th
                                        class={classes!(
                                            "amount",
                                            "sortable",
                                            (*sort_column == SortColumn::GainLoss).then(|| match *sort_direction {
                                                SortDirection::Asc => "sort-asc",
                                                SortDirection::Desc => "sort-desc",
                                            })
                                        )}
                                        onclick={on_sort(SortColumn::GainLoss)}
                                    >
                                        {"Gain/Loss"}
                                    </th>
                                    <th
                                        class={classes!(
                                            "amount",
                                            "sortable",
                                            (*sort_column == SortColumn::ReturnPercent).then(|| match *sort_direction {
                                                SortDirection::Asc => "sort-asc",
                                                SortDirection::Desc => "sort-desc",
                                            })
                                        )}
                                        onclick={on_sort(SortColumn::ReturnPercent)}
                                    >
                                        {"Return %"}
                                    </th>
                                </tr>
                            </thead>
                            <tbody>
                                {for sorted_entries.iter().map(|entry| {
                                    // Convert values to display currency
                                    let invested = entry.invested_in_currency(currency, rates).unwrap_or(rust_decimal::Decimal::ZERO);
                                    let current_value = entry.current_value_in_currency(currency, rates).unwrap_or(rust_decimal::Decimal::ZERO);
                                    let gain_loss = current_value - invested;
                                    let gain_loss_class = if gain_loss >= rust_decimal::Decimal::ZERO {
                                        "gain"
                                    } else {
                                        "loss"
                                    };

                                    html! {
                                        <tr>
                                            <td><strong>{&entry.platform}</strong>{" ("}{entry.currency.code()}{")"}</td>
                                            <td class="amount">{DashboardStats::format_currency(&stats, invested)}</td>
                                            <td class="amount">{DashboardStats::format_currency(&stats, current_value)}</td>
                                            <td class={classes!("amount", gain_loss_class)}>
                                                {DashboardStats::format_currency(&stats, gain_loss)}
                                            </td>
                                            <td class={classes!("amount", gain_loss_class)}>
                                                {DashboardStats::format_percent(entry.profit_loss_percent())}
                                            </td>
                                        </tr>
                                    }
                                })}
                            </tbody>
                            <tfoot>
                                <tr class="fw-bold">
                                    <td>{"Total"}</td>
                                    <td class="amount">{stats.format_currency(stats.total_invested)}</td>
                                    <td class="amount">{stats.format_currency(stats.current_value)}</td>
                                    <td class={classes!("amount", if stats.total_gain_loss >= rust_decimal::Decimal::ZERO { "gain" } else { "loss" })}>
                                        {stats.format_currency(stats.total_gain_loss)}
                                    </td>
                                    <td class={classes!("amount", if stats.total_gain_loss >= rust_decimal::Decimal::ZERO { "gain" } else { "loss" })}>
                                        {DashboardStats::format_percent(stats.total_gain_loss_percent)}
                                    </td>
                                </tr>
                            </tfoot>
                        </table>
                    </div>
                </div>
            </div>
        </div>
    }
}
