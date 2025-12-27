use yew::prelude::*;

use crate::services::MockDataService;
use crate::utils::DashboardStats;

#[function_component(Home)]
pub fn home() -> Html {
    // Load mock data
    let current_snapshot = MockDataService::get_latest_snapshot();
    let previous_snapshot = MockDataService::get_previous_snapshot();
    let currency = MockDataService::get_primary_currency();

    // Calculate stats
    let stats = DashboardStats::calculate(&current_snapshot, &previous_snapshot, currency);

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

    html! {
        <div class="container mt-4">
            <h1 class="mb-4">{"Dashboard"}</h1>

            // Summary cards
            <div class="row g-3 mb-4">
                <div class="col-md-4">
                    <div class="card summary-card">
                        <div class="card-body">
                            <h5 class="card-title">{"Total Net Worth"}</h5>
                            <p class="card-value amount">{stats.format_currency(stats.current_value)}</p>
                            <small class="text-muted">{format!("As of {}", current_snapshot.date.format("%B %d, %Y"))}</small>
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

            // Chart placeholder
            <div class="card mb-4">
                <div class="card-header">
                    <h5 class="mb-0">{"Net Worth Over Time"}</h5>
                </div>
                <div class="card-body text-center" style="min-height: 300px;">
                    <div class="d-flex align-items-center justify-content-center h-100">
                        <p class="text-muted">{"Chart visualization coming soon..."}</p>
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
                                    <th>{"Platform"}</th>
                                    <th class="amount">{"Invested"}</th>
                                    <th class="amount">{"Current Value"}</th>
                                    <th class="amount">{"Gain/Loss"}</th>
                                    <th class="amount">{"Return %"}</th>
                                </tr>
                            </thead>
                            <tbody>
                                {for current_snapshot.entries.iter().map(|entry| {
                                    let gain_loss = entry.profit_loss_czk();
                                    let gain_loss_class = if gain_loss >= rust_decimal::Decimal::ZERO {
                                        "gain"
                                    } else {
                                        "loss"
                                    };

                                    html! {
                                        <tr>
                                            <td><strong>{&entry.platform}</strong></td>
                                            <td class="amount">{DashboardStats::format_currency(&stats, entry.invested_czk)}</td>
                                            <td class="amount">{DashboardStats::format_currency(&stats, entry.current_value_czk)}</td>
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
