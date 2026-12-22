use rust_decimal::prelude::ToPrimitive;
use serde_json::json;
use yew::prelude::*;

use super::{chart_js::ChartPalette, portfolio_chart::PortfolioChart};
use crate::{
    hooks::Theme,
    models::{Currency, StoredSnapshot},
    utils::format_compact_date_locale,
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
                format_compact_date_locale(snapshot.date),
                snapshot.total_value_in_currency(props.currency),
            )
        })
        .collect::<Vec<_>>();

    let palette = ChartPalette::for_theme(props.theme);
    let config = json!({
        "type": "line",
        "data": {
            "labels": points.iter().map(|(label, _)| label).collect::<Vec<_>>(),
            "datasets": [{
                "label": format!("Net Worth ({})", props.currency.symbol()),
                "data": points.iter().map(|(_, amount)| amount.and_then(|amount| amount.to_f64())).collect::<Vec<_>>(),
                "borderColor": palette.net_worth,
                "backgroundColor": palette.net_worth_fill,
                "pointBackgroundColor": palette.net_worth,
                "tension": 0.1,
                "fill": true
            }]
        },
        "options": {
            "responsive": true,
            "maintainAspectRatio": false,
            "animation": false,
            "plugins": { "legend": { "labels": { "color": palette.text } } },
            "scales": {
                "x": { "ticks": { "color": palette.text, "maxRotation": 0 }, "grid": { "display": false } },
                "y": { "beginAtZero": false, "ticks": { "color": palette.text }, "grid": { "color": palette.grid } }
            }
        }
    });
    html! {
        <PortfolioChart title="Net worth over time" label_heading="Snapshot date" value_heading="Net worth"
            currency={props.currency} {points} {config} />
    }
}
