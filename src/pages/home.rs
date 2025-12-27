use yew::prelude::*;

#[function_component(Home)]
pub fn home() -> Html {
    html! {
        <div class="container mt-4">
            <h1 class="mb-4">{"Dashboard"}</h1>

            // Summary cards
            <div class="row g-3 mb-4">
                <div class="col-md-4">
                    <div class="card summary-card">
                        <div class="card-body">
                            <h5 class="card-title">{"Total Net Worth"}</h5>
                            <p class="card-value amount">{"—"}</p>
                            <small class="text-muted">{"As of today"}</small>
                        </div>
                    </div>
                </div>
                <div class="col-md-4">
                    <div class="card summary-card">
                        <div class="card-body">
                            <h5 class="card-title">{"Monthly Change"}</h5>
                            <p class="card-value amount">{"—"}</p>
                            <small class="text-muted">{"vs last month"}</small>
                        </div>
                    </div>
                </div>
                <div class="col-md-4">
                    <div class="card summary-card">
                        <div class="card-body">
                            <h5 class="card-title">{"YTD Change"}</h5>
                            <p class="card-value amount">{"—"}</p>
                            <small class="text-muted">{"Year to date"}</small>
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

            // Platform breakdown placeholder
            <div class="card">
                <div class="card-header">
                    <h5 class="mb-0">{"Platform Breakdown"}</h5>
                </div>
                <div class="card-body">
                    <p class="text-muted">{"Platform breakdown table coming soon..."}</p>
                </div>
            </div>
        </div>
    }
}
