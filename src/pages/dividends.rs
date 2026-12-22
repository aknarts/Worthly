use std::{cell::Cell, rc::Rc};

use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;

use super::dividend_import::Trading212ImportForm;

use crate::{
    components::{context::backend_context::BackendContext, Loading},
    services::backend::{self, DividendPage},
};

#[function_component(Dividends)]
pub fn dividends() -> Html {
    let backend_context = use_context::<BackendContext>();
    let on_expired = backend_context
        .as_ref()
        .map(|context| context.on_expired.clone());
    let cursors = use_state(Vec::<String>::new);
    let result = use_state(|| None::<Result<DividendPage, String>>);
    let refresh = use_state(|| 0u32);

    {
        let result = result.clone();
        let cursor = cursors.last().cloned();
        use_effect_with(
            (cursor, on_expired.clone(), *refresh),
            move |(cursor, on_expired, _)| {
                let cancelled = Rc::new(Cell::new(false));
                if let Some(on_expired) = on_expired.clone() {
                    let cursor = cursor.clone();
                    let cancelled = cancelled.clone();
                    spawn_local(async move {
                        let page = backend::load_dividends(cursor.as_deref()).await;
                        if cancelled.get() {
                            return;
                        }
                        match page {
                            Ok(page) => result.set(Some(Ok(page))),
                            Err(error) if error.signed_out() => on_expired.emit(()),
                            Err(error) => result.set(Some(Err(error.message))),
                        }
                    });
                }
                move || cancelled.set(true)
            },
        );
    }

    let content = match (&on_expired, result.as_ref()) {
        (None, _) => {
            html! { <p>{"Sign in to view and import dividends."}</p> }
        }
        (_, None) => html! { <Loading /> },
        (_, Some(Err(message))) => {
            let retry = {
                let result = result.clone();
                let refresh = refresh.clone();
                Callback::from(move |_| {
                    result.set(None);
                    refresh.set(refresh.wrapping_add(1));
                })
            };
            html! {
                <div class="alert alert-danger">
                    <p role="alert">{message}</p>
                    <button class="btn btn-outline-danger" type="button" onclick={retry}>{"Retry loading dividends"}</button>
                </div>
            }
        }
        (_, Some(Ok(page))) => {
            let previous = {
                let cursors = cursors.clone();
                let result = result.clone();
                Callback::from(move |_: MouseEvent| {
                    let mut history = (*cursors).clone();
                    history.pop();
                    result.set(None);
                    cursors.set(history);
                })
            };
            let next = {
                let cursors = cursors.clone();
                let result = result.clone();
                let next_before = page.next_before.clone();
                Callback::from(move |_: MouseEvent| {
                    if let Some(cursor) = &next_before {
                        let mut history = (*cursors).clone();
                        history.push(cursor.clone());
                        result.set(None);
                        cursors.set(history);
                    }
                })
            };
            html! {
                <>
                    if page.dividends.is_empty() {
                        <p class="text-body-secondary">{"No dividend payments recorded."}</p>
                    } else {
                        <h2 class="h5 mb-3" id="dividend-payments">{"Dividend payments"}</h2>
                        <div class="table-responsive" role="region" aria-labelledby="dividend-payments" tabindex="0">
                            <table class="table table-hover align-middle">
                                <thead>
                                    <tr>
                                        <th scope="col">{"Payment date"}</th>
                                        <th scope="col">{"Ticker"}</th>
                                        <th scope="col">{"Platform"}</th>
                                        <th scope="col" class="text-end">{"Amount"}</th>
                                        <th scope="col" class="text-end">{"Withholding tax"}</th>
                                    </tr>
                                </thead>
                                <tbody>
                                    {for page.dividends.iter().map(|payment| html! {
                                        <tr key={payment.id.clone()}>
                                            <td class="text-nowrap">{&payment.date}</td>
                                            <td>{&payment.ticker}</td>
                                            <td>{&payment.platform}</td>
                                            <td class="text-end text-nowrap">{format!("{} {}", payment.amount, payment.currency)}</td>
                                            <td class="text-end text-nowrap">
                                                {match payment.tax.as_ref().zip(payment.tax_currency.as_ref()) {
                                                    Some((tax, currency)) => format!("{tax} {currency}"),
                                                    None => "Unknown".into(),
                                                }}
                                            </td>
                                        </tr>
                                    })}
                                </tbody>
                            </table>
                        </div>
                    }
                    if !cursors.is_empty() || page.next_before.is_some() {
                        <nav class="d-flex flex-wrap align-items-center gap-2" aria-label="Dividend pages">
                            <button type="button" class="btn btn-outline-secondary" onclick={previous}
                                disabled={cursors.is_empty()}>{"Newer"}</button>
                            <span>{format!("Page {}", cursors.len() + 1)}</span>
                            <button type="button" class="btn btn-outline-secondary" onclick={next}
                                disabled={page.next_before.is_none()}>{"Older"}</button>
                        </nav>
                    }
                </>
            }
        }
    };
    let on_imported = Callback::from(move |()| {
        cursors.set(Vec::new());
        result.set(None);
        refresh.set(refresh.wrapping_add(1));
    });
    html! {
        <div class="container py-4">
            <div class="d-flex flex-wrap justify-content-between align-items-center gap-2 mb-3">
                <h1 class="mb-0">{"Dividends"}</h1>
                <a class="btn btn-outline-secondary" href="/#dividend-charts">{"Dividend charts"}</a>
            </div>
            if let Some(context) = backend_context {
                <Trading212ImportForm platforms={context.portfolio.platforms.into_iter().map(|platform| platform.name).collect::<Vec<_>>()}
                    on_expired={context.on_expired} {on_imported} />
            }
            {content}
        </div>
    }
}
