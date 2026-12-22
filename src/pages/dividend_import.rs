use gloo::timers::future::TimeoutFuture;
use std::{cell::Cell, collections::BTreeMap, rc::Rc};
use wasm_bindgen_futures::spawn_local;
use web_sys::{HtmlInputElement, HtmlSelectElement};
use yew::prelude::*;

use crate::services::backend::{
    self, DividendDuplicateDecision, DividendFetchStatus, DividendImportPreview,
    DividendImportResult, Trading212Connections, Trading212Import,
};

#[derive(Properties, PartialEq)]
pub(super) struct ImportProps {
    pub platforms: Vec<String>,
    pub on_expired: Callback<()>,
    pub on_imported: Callback<()>,
}

enum Stage {
    Checking,
    Form,
    Loading(&'static str),
    Fetching {
        platform: String,
        pages: usize,
        retry_in_seconds: Option<u64>,
    },
    Preview {
        platform: String,
        preview: DividendImportPreview,
    },
    Imported(DividendImportResult),
    Error(String),
}

impl From<DividendFetchStatus> for Stage {
    fn from(status: DividendFetchStatus) -> Self {
        match status {
            DividendFetchStatus::Fetching {
                platform,
                pages,
                retry_in_seconds,
            } => Self::Fetching {
                platform,
                pages,
                retry_in_seconds,
            },
            DividendFetchStatus::Ready { platform, preview } => Self::Preview { platform, preview },
            DividendFetchStatus::Failed { message } => Self::Error(message),
        }
    }
}

impl Stage {
    fn blocks_form(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Loading(_) | Self::Fetching { .. } | Self::Preview { .. }
        )
    }
}

#[function_component(Trading212ImportForm)]
pub(super) fn trading212_import(props: &ImportProps) -> Html {
    let stage = use_state(|| Stage::Checking);
    let platform = use_state(|| {
        props
            .platforms
            .iter()
            .find(|name| name.eq_ignore_ascii_case("Trading 212"))
            .cloned()
            .unwrap_or_default()
    });
    let api_key = use_node_ref();
    let api_secret = use_node_ref();
    let from_override = use_state(|| None::<String>);
    let latest_recorded = use_state(|| None::<Option<String>>);
    let refresh_from = use_state(|| 0u32);
    let through = use_node_ref();
    let demo = use_state(|| false);
    let remember = use_node_ref();
    let connections = use_state(Trading212Connections::default);
    let decisions = use_state(BTreeMap::<String, DividendDuplicateDecision>::new);
    let duplicate_page = use_state(|| 0usize);
    {
        let latest_recorded = latest_recorded.clone();
        let on_expired = props.on_expired.clone();
        use_effect_with(
            ((*platform).clone(), *demo, *refresh_from),
            move |(platform, demo, _)| {
                let cancelled = Rc::new(Cell::new(false));
                if !platform.is_empty() {
                    let platform = platform.clone();
                    let demo = *demo;
                    let cancelled = cancelled.clone();
                    spawn_local(async move {
                        let result = backend::latest_recorded_trading212(&platform, demo).await;
                        if cancelled.get() {
                            return;
                        }
                        match result {
                            Ok(date) => latest_recorded.set(Some(date)),
                            Err(error) if error.signed_out() => on_expired.emit(()),
                            Err(_) => latest_recorded.set(Some(None)),
                        }
                    });
                }
                move || cancelled.set(true)
            },
        );
    }
    let from_value = from_override
        .as_ref()
        .or_else(|| latest_recorded.as_ref().and_then(Option::as_ref))
        .cloned()
        .unwrap_or_default();
    let from_loading = !platform.is_empty() && latest_recorded.is_none();
    {
        let decisions = decisions.clone();
        let duplicate_page = duplicate_page.clone();
        let preview_id = match &*stage {
            Stage::Preview { preview, .. } => preview.preview_id.clone(),
            _ => None,
        };
        use_effect_with(preview_id, move |_| {
            decisions.set(BTreeMap::new());
            duplicate_page.set(0);
        });
    }
    let saved = connections
        .connections
        .iter()
        .any(|entry| entry.platform == *platform && entry.demo == *demo);
    let refresh_connections = {
        let connections = connections.clone();
        let on_expired = props.on_expired.clone();
        Callback::from(move |()| {
            let connections = connections.clone();
            let on_expired = on_expired.clone();
            spawn_local(async move {
                match backend::trading212_connections().await {
                    Ok(current) => connections.set(current),
                    Err(error) if error.signed_out() => on_expired.emit(()),
                    Err(_) => {}
                }
            });
        })
    };
    {
        let refresh_connections = refresh_connections.clone();
        use_effect_with((), move |_| refresh_connections.emit(()));
    }
    {
        let stage = stage.clone();
        let on_expired = props.on_expired.clone();
        let checking = matches!(*stage, Stage::Checking);
        let polling = checking || matches!(*stage, Stage::Fetching { .. });
        use_effect_with(polling, move |polling| {
            let cancelled = Rc::new(Cell::new(false));
            if *polling {
                let cancelled = cancelled.clone();
                spawn_local(async move {
                    let mut found = !checking;
                    loop {
                        let response = backend::trading212_preview_status().await;
                        if cancelled.get() {
                            return;
                        }
                        match response {
                            Ok(Some(status @ DividendFetchStatus::Fetching { .. })) => {
                                found = true;
                                stage.set(status.into());
                            }
                            Ok(Some(status)) => {
                                stage.set(status.into());
                                return;
                            }
                            Ok(None) => {
                                stage.set(if found {
                                    Stage::Error(
                                        "This fetch has expired. Preview the import again.".into(),
                                    )
                                } else {
                                    Stage::Form
                                });
                                return;
                            }
                            Err(error) if error.signed_out() => {
                                on_expired.emit(());
                                return;
                            }
                            Err(error) => {
                                stage.set(Stage::Error(error.message));
                                return;
                            }
                        }
                        TimeoutFuture::new(2000).await;
                        if cancelled.get() {
                            return;
                        }
                    }
                });
            }
            move || cancelled.set(true)
        });
    }
    let preview = {
        let (platform, api_key, api_secret) =
            (platform.clone(), api_key.clone(), api_secret.clone());
        let from = nonempty(from_value.clone());
        let (through, demo) = (through.clone(), demo.clone());
        let remember = remember.clone();
        let stage = stage.clone();
        let on_expired = props.on_expired.clone();
        let refresh_connections = refresh_connections.clone();
        Callback::from(move |event: SubmitEvent| {
            event.prevent_default();
            if stage.blocks_form() || from_loading {
                return;
            }
            let input = Trading212Import {
                platform: (*platform).clone(),
                api_key: take_password(&api_key),
                api_secret: take_password(&api_secret),
                save_connection: remember
                    .cast::<HtmlInputElement>()
                    .is_some_and(|input| input.checked()),
                from: from.clone(),
                through: input_value(&through),
                demo: *demo,
            };
            let saved_connection = input.save_connection;
            stage.set(Stage::Loading("Starting the Trading 212 fetch…"));
            let stage = stage.clone();
            let on_expired = on_expired.clone();
            let refresh_connections = refresh_connections.clone();
            spawn_local(async move {
                match backend::preview_trading212(input).await {
                    Ok(status) => stage.set(status.into()),
                    Err(error) if error.signed_out() => on_expired.emit(()),
                    Err(error) => stage.set(Stage::Error(error.message)),
                }
                if saved_connection {
                    refresh_connections.emit(());
                }
            });
        })
    };
    let forget = {
        let stage = stage.clone();
        let platform = platform.clone();
        let demo = demo.clone();
        let on_expired = props.on_expired.clone();
        let connection_state = connections.clone();
        Callback::from(move |_| {
            stage.set(Stage::Loading("Removing saved credentials…"));
            let platform = (*platform).clone();
            let demo = *demo;
            let stage = stage.clone();
            let on_expired = on_expired.clone();
            let connection_state = connection_state.clone();
            spawn_local(async move {
                let result = match backend::forget_trading212(&platform, demo).await {
                    Ok(()) => backend::trading212_connections().await,
                    Err(error) => Err(error),
                };
                match result {
                    Ok(current) => {
                        connection_state.set(current);
                        stage.set(Stage::Form);
                    }
                    Err(error) if error.signed_out() => on_expired.emit(()),
                    Err(error) => stage.set(Stage::Error(error.message)),
                }
            });
        })
    };

    let result = match &*stage {
        Stage::Checking | Stage::Form => Html::default(),
        Stage::Loading(message) => html! { <p class="mt-3 mb-0" role="status">{*message}</p> },
        Stage::Fetching {
            platform,
            pages,
            retry_in_seconds,
        } => {
            let message = match retry_in_seconds {
                Some(seconds) => {
                    format!("Trading 212 rate limit reached. Resuming in about {seconds} seconds.")
                }
                None => "Fetching dividend history…".to_owned(),
            };
            html! {
                <p class="mt-3 mb-0" role="status">
                    {format!("{platform} · {pages} pages read. {message}")}
                </p>
            }
        }
        Stage::Error(message) => {
            html! { <p class="alert alert-danger mt-3 mb-0" role="alert">{message}</p> }
        }
        Stage::Imported(result) => {
            let message = match result.inserted {
                0 => "Saved the dividend review.".to_owned(),
                1 => "Imported 1 dividend payment.".to_owned(),
                count => format!("Imported {count} dividend payments."),
            };
            html! { <div class="alert alert-success mt-3 mb-0" role="status">
                {message}
                if result.needs_review > 0 {
                    <p class="mb-0">{format!("{} possible duplicates were skipped. You can review them in your next preview.", result.needs_review)}</p>
                }
                if result.conflicts > 0 {
                    <p class="mb-0">{format!("{} changed broker references were skipped.", result.conflicts)}</p>
                }
            </div> }
        }
        Stage::Preview { platform, preview } => {
            let apply = {
                let id = preview.preview_id.clone();
                let stage = stage.clone();
                let on_expired = props.on_expired.clone();
                let on_imported = props.on_imported.clone();
                let latest_recorded = latest_recorded.clone();
                let refresh_from = refresh_from.clone();
                let decisions = (*decisions).clone();
                Callback::from(move |_| {
                    let Some(id) = id.clone() else { return };
                    stage.set(Stage::Loading("Saving dividend payments…"));
                    let stage = stage.clone();
                    let on_expired = on_expired.clone();
                    let on_imported = on_imported.clone();
                    let latest_recorded = latest_recorded.clone();
                    let refresh_from = refresh_from.clone();
                    let decisions = decisions.clone();
                    spawn_local(async move {
                        match backend::apply_trading212(&id, &decisions).await {
                            Ok(result) => {
                                latest_recorded.set(None);
                                refresh_from.set(refresh_from.wrapping_add(1));
                                on_imported.emit(());
                                stage.set(Stage::Imported(result));
                            }
                            Err(error) if error.signed_out() => on_expired.emit(()),
                            Err(error) => stage.set(Stage::Error(error.message)),
                        }
                    });
                })
            };
            let reset = {
                let stage = stage.clone();
                Callback::from(move |_| stage.set(Stage::Form))
            };
            let duplicate_count = preview.possible_duplicates.len();
            let per_page = 20;
            let page_count = duplicate_count.div_ceil(per_page);
            let selected_new = decisions
                .values()
                .any(|decision| matches!(decision, DividendDuplicateDecision::KeepSeparate));
            let action = if preview.new_payments > 0 || selected_new {
                "Import payments"
            } else {
                "Save matches"
            };
            html! {
                <div class="mt-3">
                    <h3 class="h6">{"Import preview"}</h3>
                    <p class="mb-1">{platform}</p>
                    <p role="status">{format!("{} new · {} already recorded · {} skipped for missing gross data", preview.new_payments, preview.already_recorded, preview.missing_gross)}</p>
                    if preview.matches > 0 {
                        <p>{format!("Matched payments from earlier imports: {}. Worthly will keep the saved rows and remember the Trading 212 references.", preview.matches)}</p>
                    }
                    if preview.conflicts > 0 {
                        <p class="alert alert-warning" role="alert">{"Some saved Trading 212 references now have different payment details. Those payments will be skipped."}</p>
                    }
                    if !preview.sample.is_empty() {
                        <div class="table-responsive" tabindex="0" role="region" aria-label="New dividend payments">
                            <table class="table table-sm mb-3">
                                <caption class="caption-top pt-0">{format!("Showing {} of {} new payments", preview.sample.len(), preview.new_payments)}</caption>
                                <thead><tr>
                                    <th scope="col">{"Payment date"}</th>
                                    <th scope="col">{"Ticker"}</th>
                                    <th scope="col" class="text-end">{"Gross amount"}</th>
                                </tr></thead>
                                <tbody>
                                    {for preview.sample.iter().map(|payment| html! { <tr>
                                        <td class="text-nowrap">{&payment.date}</td>
                                        <td>{&payment.ticker}</td>
                                        <td class="text-end text-nowrap">{format!("{} {}", payment.amount, payment.currency)}</td>
                                    </tr> })}
                                </tbody>
                            </table>
                        </div>
                    }
                    if duplicate_count > 0 {
                        <div class="mb-3">
                            <h4 class="h6">{format!("Possible duplicates ({duplicate_count})")}</h4>
                            <p>{"Match a payment to a saved row or import it separately. Worthly skips any possible duplicate you leave undecided."}</p>
                            <div class="table-responsive" tabindex="0" role="region" aria-label="Possible duplicate dividend payments">
                                <table class="table table-sm align-middle">
                                    <thead><tr>
                                        <th scope="col">{"Payment date"}</th>
                                        <th scope="col">{"Ticker"}</th>
                                        <th scope="col">{"Gross amount"}</th>
                                        <th scope="col">{"Resolve payment"}</th>
                                    </tr></thead>
                                    <tbody>
                                        {for preview.possible_duplicates.iter().skip(*duplicate_page * per_page).take(per_page).map(|possible| {
                                            let payment = &possible.payment;
                                            let id = payment.source_id.clone();
                                            let change = {
                                                let id = id.clone();
                                                let decisions = decisions.clone();
                                                Callback::from(move |event: Event| {
                                                    let select = event.target_unchecked_into::<HtmlSelectElement>();
                                                    let mut selected = (*decisions).clone();
                                                    match select.value().as_str() {
                                                        "separate" => { selected.insert(id.clone(), DividendDuplicateDecision::KeepSeparate); }
                                                        value if value.starts_with("match:") => {
                                                            selected.insert(id.clone(), DividendDuplicateDecision::Match { recorded_source_id: value[6..].to_owned() });
                                                        }
                                                        _ => { selected.remove(&id); }
                                                    }
                                                    decisions.set(selected);
                                                })
                                            };
                                            let decision = decisions.get(&id);
                                            html! {
                                                <tr key={id.clone()}>
                                                    <td class="text-nowrap">{&payment.date}</td>
                                                    <td>{&payment.ticker}</td>
                                                    <td class="text-nowrap">{format!("{} {}", payment.amount, payment.currency)}</td>
                                                    <td>
                                                        <select class="form-select form-select-sm" aria-label={format!("Resolve {} payment on {}", payment.ticker, payment.date)} onchange={change}>
                                                            <option value="" selected={decision.is_none()}>{"Skip for now"}</option>
                                                            <option value="separate" selected={matches!(decision, Some(DividendDuplicateDecision::KeepSeparate))}>{"Import as separate payment"}</option>
                                                            {for possible.candidates.iter().map(|candidate| {
                                                                let used = decisions.iter().any(|(source, choice)| source != &id && matches!(choice, DividendDuplicateDecision::Match { recorded_source_id } if recorded_source_id == &candidate.source_id));
                                                                html! { <option value={format!("match:{}", candidate.source_id)} disabled={used}
                                                                    selected={matches!(decision, Some(DividendDuplicateDecision::Match { recorded_source_id }) if recorded_source_id == &candidate.source_id)}>
                                                                    {format!("Match {} · {} · {} {}", candidate.date, candidate.ticker, candidate.amount, candidate.currency)}
                                                                </option> }
                                                            })}
                                                        </select>
                                                    </td>
                                                </tr>
                                            }
                                        })}
                                    </tbody>
                                </table>
                            </div>
                            if page_count > 1 {
                                <div class="d-flex flex-wrap align-items-center gap-2">
                                    <button type="button" class="btn btn-sm btn-outline-secondary" disabled={*duplicate_page == 0} onclick={{
                                        let duplicate_page = duplicate_page.clone();
                                        Callback::from(move |_| duplicate_page.set(duplicate_page.saturating_sub(1)))
                                    }}>{"Previous"}</button>
                                    <span>{format!("{} / {page_count}", *duplicate_page + 1)}</span>
                                    <button type="button" class="btn btn-sm btn-outline-secondary" disabled={*duplicate_page + 1 >= page_count} onclick={{
                                        let duplicate_page = duplicate_page.clone();
                                        Callback::from(move |_| duplicate_page.set(*duplicate_page + 1))
                                    }}>{"Next"}</button>
                                </div>
                            }
                        </div>
                    }
                    <div class="d-flex flex-wrap gap-2">
                        if preview.preview_id.is_some() {
                            <button type="button" class="btn btn-primary" disabled={preview.new_payments == 0 && preview.matches == 0 && decisions.is_empty()} onclick={apply}>{action}</button>
                        }
                        <button type="button" class="btn btn-outline-secondary" onclick={reset}>{"Edit import"}</button>
                    </div>
                </div>
            }
        }
    };

    html! {
        <details class="card mb-4">
            <summary class="card-header fw-medium">{"Import from Trading 212"}</summary>
            <div class="card-body">
                if props.platforms.is_empty() {
                    <p class="mb-0">{"Add a platform in Worthly before importing dividends."}</p>
                } else {
                    <form onsubmit={preview} autocomplete="off">
                        <fieldset disabled={stage.blocks_form()}>
                            <div class="row g-3 mb-3">
                                <div class="col-12 col-md-4">
                                    <label class="form-label" for="t212-platform">{"Worthly platform"}</label>
                                    <select class="form-select" id="t212-platform" required=true onchange={{
                                        let platform = platform.clone();
                                        let from_override = from_override.clone();
                                        let latest_recorded = latest_recorded.clone();
                                        Callback::from(move |event: Event| {
                                            from_override.set(None);
                                            latest_recorded.set(None);
                                            platform.set(event.target_unchecked_into::<HtmlSelectElement>().value());
                                        })
                                    }}>
                                        <option value="" selected={platform.is_empty()}>{"Choose a platform"}</option>
                                        {for props.platforms.iter().map(|name| html! {
                                            <option value={name.clone()} selected={name == &*platform}>{name}</option>
                                        })}
                                    </select>
                                </div>
                                if !saved {
                                    <div class="col-12 col-md-4">
                                        <label class="form-label" for="t212-api-key">{"API key"}</label>
                                        <input type="password" class="form-control" id="t212-api-key" ref={api_key} maxlength="1024" autocomplete="off" required=true />
                                    </div>
                                    <div class="col-12 col-md-4">
                                        <label class="form-label" for="t212-api-secret">{"API secret (optional)"}</label>
                                        <input type="password" class="form-control" id="t212-api-secret" ref={api_secret} maxlength="1024" autocomplete="off" />
                                    </div>
                                }
                                <div class="col-12 col-sm-6 col-md-4">
                                    <label class="form-label" for="t212-from">{"From (optional)"}</label>
                                    <input type="date" class="form-control" id="t212-from" value={from_value} oninput={{
                                        let from_override = from_override.clone();
                                        Callback::from(move |event: InputEvent| {
                                            from_override.set(Some(event.target_unchecked_into::<HtmlInputElement>().value()));
                                        })
                                    }} />
                                </div>
                                <div class="col-12 col-sm-6 col-md-4">
                                    <label class="form-label" for="t212-through">{"Through (optional)"}</label>
                                    <input type="date" class="form-control" id="t212-through" ref={through} />
                                </div>
                                <div class="col-12 col-md-4 align-self-end">
                                    <div class="form-check py-md-2">
                                        <input type="checkbox" class="form-check-input" id="t212-demo" checked={*demo} onchange={{
                                            let demo = demo.clone();
                                            let from_override = from_override.clone();
                                            let latest_recorded = latest_recorded.clone();
                                            Callback::from(move |event: Event| {
                                                from_override.set(None);
                                                latest_recorded.set(None);
                                                demo.set(event.target_unchecked_into::<HtmlInputElement>().checked());
                                            })
                                        }} />
                                        <label class="form-check-label" for="t212-demo">{"Demo account"}</label>
                                    </div>
                                </div>
                            </div>
                            if !saved {
                                <p class="form-text">{"Use a key with dividend history access. Leave the secret blank for a legacy key."}</p>
                                if connections.storage_enabled {
                                    <div class="form-check mb-3">
                                        <input type="checkbox" class="form-check-input" id="t212-remember" ref={remember} />
                                        <label class="form-check-label" for="t212-remember">{"Remember this connection"}</label>
                                    </div>
                                }
                            }
                            if !matches!(*stage, Stage::Preview { .. }) {
                                <div class="d-flex flex-wrap gap-2">
                                    <button type="submit" class="btn btn-primary" disabled={from_loading}>{if saved { "Refetch dividends" } else { "Preview dividends" }}</button>
                                    if saved {
                                        <button type="button" class="btn btn-outline-secondary" onclick={forget}>{"Forget connection"}</button>
                                    }
                                </div>
                            }
                        </fieldset>
                    </form>
                    {result}
                }
            </div>
        </details>
    }
}

fn input_value(input: &NodeRef) -> Option<String> {
    input
        .cast::<HtmlInputElement>()
        .and_then(|input| nonempty(input.value()))
}

fn take_password(input: &NodeRef) -> Option<String> {
    let input = input.cast::<HtmlInputElement>()?;
    let value = nonempty(input.value());
    input.set_value("");
    value
}

fn nonempty(value: String) -> Option<String> {
    (!value.is_empty()).then_some(value)
}
