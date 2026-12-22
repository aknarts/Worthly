use std::collections::BTreeMap;

use rust_decimal::{prelude::ToPrimitive, Decimal};
use serde_json::json;
use yew::prelude::*;

use super::portfolio_chart::PortfolioChart;
use crate::{
    hooks::Theme,
    models::{Currency, PortfolioSnapshot},
};

#[derive(Properties, PartialEq)]
pub struct AllocationChartProps {
    pub snapshot: PortfolioSnapshot,
    pub currency: Currency,
    pub theme: Theme,
}

#[function_component(AllocationChart)]
pub fn allocation_chart(props: &AllocationChartProps) -> Html {
    let mut totals = BTreeMap::new();
    for entry in &props.snapshot.entries {
        let amount =
            entry.current_value_in_currency(props.currency, &props.snapshot.exchange_rates);
        let total = totals
            .entry(entry.platform.clone())
            .or_insert(Some(Decimal::ZERO));
        *total = (*total)
            .zip(amount)
            .and_then(|(total, amount)| total.checked_add(amount));
    }
    let mut points = totals.into_iter().collect::<Vec<_>>();
    points.sort_by(|(_, a), (_, b)| b.cmp(a));

    let (text, surface) = match props.theme {
        Theme::Light => ("#495057", "#fff"),
        Theme::Dark => ("#ced4da", "#2b3035"),
    };
    let colors = [
        "#ff6384", "#36a2eb", "#ffcd56", "#4bc0c0", "#9966ff", "#ff9f40", "#c9cbcf", "#64b5f6",
        "#81c784", "#ff8a65",
    ];
    let config = json!({
        "type": "doughnut",
        "data": {
            "labels": points.iter().map(|(label, _)| label).collect::<Vec<_>>(),
            "datasets": [{
                "label": "Value",
                "data": points.iter().map(|(_, amount)| amount.and_then(|amount| amount.to_f64())).collect::<Vec<_>>(),
                "backgroundColor": colors.iter().cycle().take(points.len()).collect::<Vec<_>>(),
                "borderColor": surface,
                "borderWidth": 1
            }]
        },
        "options": {
            "responsive": true,
            "maintainAspectRatio": false,
            "animation": false,
            "plugins": { "legend": { "position": "bottom", "maxHeight": 110, "labels": { "color": text, "boxWidth": 14 } } }
        }
    });
    html! {
        <PortfolioChart title="Latest platform allocation" label_heading="Platform" value_heading="Current value"
            currency={props.currency} {points} {config} />
    }
}
