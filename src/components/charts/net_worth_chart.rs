use rust_decimal::prelude::ToPrimitive;
use serde_json::json;
use yew::prelude::*;

use super::portfolio_chart::PortfolioChart;
use crate::{
    hooks::Theme,
    models::{Currency, StoredSnapshot},
    utils::format_date_locale,
};

#[derive(Properties, PartialEq)]
pub struct NetWorthChartProps {
    pub snapshots: Vec<StoredSnapshot>,
    pub currency: Currency,
    pub theme: Theme,
}

#[function_component(NetWorthChart)]
pub fn net_worth_chart(props: &NetWorthChartProps) -> Html {
    let mut snapshots = props.snapshots.iter().collect::<Vec<_>>();
    snapshots.sort_by_key(|stored| stored.snapshot.date);
    let points = snapshots
        .into_iter()
        .map(|stored| {
            let snapshot = &stored.snapshot;
            (
                format_date_locale(snapshot.date),
                snapshot.total_value_in_currency(props.currency),
            )
        })
        .collect::<Vec<_>>();

    let (text, grid, line, fill) = match props.theme {
        Theme::Light => ("#495057", "#dee2e6", "#0f766e", "rgba(15, 118, 110, 0.13)"),
        Theme::Dark => ("#ced4da", "#414952", "#50bfb0", "rgba(80, 191, 176, 0.15)"),
    };
    let config = json!({
        "type": "line",
        "data": {
            "labels": points.iter().map(|(label, _)| label).collect::<Vec<_>>(),
            "datasets": [{
                "label": format!("Net Worth ({})", props.currency.symbol()),
                "data": points.iter().map(|(_, amount)| amount.and_then(|amount| amount.to_f64())).collect::<Vec<_>>(),
                "borderColor": line,
                "backgroundColor": fill,
                "tension": 0.1,
                "fill": true
            }]
        },
        "options": {
            "responsive": true,
            "maintainAspectRatio": false,
            "animation": false,
            "plugins": { "legend": { "labels": { "color": text } } },
            "scales": {
                "x": { "ticks": { "color": text }, "grid": { "color": grid } },
                "y": { "beginAtZero": false, "ticks": { "color": text }, "grid": { "color": grid } }
            }
        }
    });
    html! {
        <PortfolioChart title="Net worth over time" label_heading="Snapshot date" value_heading="Net worth"
            currency={props.currency} {points} {config} />
    }
}
