use yew::prelude::*;

use crate::hooks::use_platforms;
use crate::models::{AssetType, PlatformConfig};
use crate::services::backend::PlatformChange;

#[function_component(Platforms)]
pub fn platforms() -> Html {
    let platforms_handle = use_platforms();
    let editing = use_state(|| None::<PlatformConfig>);
    let show_add_form = use_state(|| false);
    let name_input = use_node_ref();
    let add_button = use_node_ref();
    {
        let name_input = name_input.clone();
        let add_button = add_button.clone();
        let previous = use_mut_ref(|| false);
        use_effect_with((*show_add_form, (*editing).clone()), move |(open, _)| {
            let was_open = previous.replace(*open);
            let target = if *open {
                name_input.cast::<web_sys::HtmlElement>()
            } else if was_open {
                add_button.cast::<web_sys::HtmlElement>()
            } else {
                None
            };
            if let Some(target) = target {
                let _ = target.focus();
            }
        });
    }

    // Form state
    let form_name = use_state(|| String::new());
    let form_asset_type = use_state(|| AssetType::Stock);
    let form_active = use_state(|| true);

    // Initialize form when editing
    {
        let editing = editing.clone();
        let form_name = form_name.clone();
        let form_asset_type = form_asset_type.clone();
        let form_active = form_active.clone();

        use_effect_with(editing.clone(), move |editing| {
            if let Some(platform) = editing.as_ref() {
                form_name.set(platform.name.clone());
                form_asset_type.set(platform.asset_type);
                form_active.set(platform.active);
            }
            || ()
        });
    }

    // Reset form
    let reset_form = {
        let form_name = form_name.clone();
        let form_asset_type = form_asset_type.clone();
        let form_active = form_active.clone();
        let editing = editing.clone();
        let show_add_form = show_add_form.clone();

        Callback::from(move |_| {
            form_name.set(String::new());
            form_asset_type.set(AssetType::Stock);
            form_active.set(true);
            editing.set(None);
            show_add_form.set(false);
        })
    };

    // Add platform handler
    let on_add_click = {
        let show_add_form = show_add_form.clone();
        let reset_form = reset_form.clone();

        Callback::from(move |_| {
            reset_form.emit(());
            show_add_form.set(true);
        })
    };

    // Save platform (add or update)
    let on_save = {
        let platforms_handle = platforms_handle.clone();
        let form_name = form_name.clone();
        let form_asset_type = form_asset_type.clone();
        let form_active = form_active.clone();
        let editing = editing.clone();
        let reset_form = reset_form.clone();

        Callback::from(move |e: SubmitEvent| {
            e.prevent_default();

            let name = (*form_name).trim().to_string();
            if name.is_empty() {
                return;
            }

            let platform = PlatformConfig::new(name, *form_asset_type, *form_active);

            let action = if let Some(old_platform) = (*editing).as_ref() {
                PlatformChange::Update {
                    name: old_platform.name.clone(),
                    platform,
                }
            } else {
                PlatformChange::Add { platform }
            };
            let reset_form = reset_form.clone();
            platforms_handle.change.emit((
                action,
                Callback::from(move |result: Result<(), String>| {
                    if result.is_ok() {
                        reset_form.emit(());
                    }
                }),
            ));
        })
    };

    // Edit platform handler
    let on_edit = {
        let editing = editing.clone();
        let show_add_form = show_add_form.clone();

        Callback::from(move |platform: PlatformConfig| {
            editing.set(Some(platform));
            show_add_form.set(true);
        })
    };

    // Delete platform handler
    let on_delete = {
        let platforms_handle = platforms_handle.clone();

        Callback::from(move |name: String| {
            if gloo::dialogs::confirm(&format!(
                "Are you sure you want to delete platform '{}'? This action cannot be undone.",
                name
            )) {
                platforms_handle
                    .change
                    .emit((PlatformChange::Delete { name }, Callback::from(|_| ())));
            }
        })
    };

    // Reset to defaults handler
    let on_reset_defaults = {
        let platforms_handle = platforms_handle.clone();

        Callback::from(move |_| {
            let message = if platforms_handle.connected_mode {
                "Restore the default platforms and mark custom platforms inactive? Snapshot history will be kept."
            } else {
                "Are you sure you want to reset all platforms to defaults? This will remove any custom platforms you've added."
            };
            if gloo::dialogs::confirm(message) {
                platforms_handle.change.emit((
                    PlatformChange::Reset {
                        defaults: PlatformConfig::defaults(),
                    },
                    Callback::from(|_| ()),
                ));
            }
        })
    };

    html! {
        <div class="container mt-4">
            <div class="d-flex flex-wrap gap-3 justify-content-between align-items-center mb-4">
                <h1 class="mb-0">{"Platform Management"}</h1>
                <div class="d-flex flex-wrap gap-2">
                    <button
                        type="button"
                        class="btn btn-outline-secondary"
                        onclick={on_reset_defaults}
                        title="Reset to default platforms"
                    >
                        <i class="bi bi-arrow-clockwise me-2"></i>
                        {"Reset to Defaults"}
                    </button>
                    <button
                        type="button"
                        class="btn btn-primary"
                        onclick={on_add_click}
                        ref={add_button}
                    >
                        <i class="bi bi-plus-circle me-2"></i>
                        {"Add Platform"}
                    </button>
                </div>
            </div>

            // Error message
            {if let Some(error) = &platforms_handle.error {
                html! {
                    <div class="alert alert-danger alert-dismissible fade show mb-4" role="alert">
                        <i class="bi bi-exclamation-triangle-fill me-2"></i>
                        {error}
                        <button
                            type="button"
                            class="btn-close"
                            onclick={{
                                let clear_error = platforms_handle.clear_error.clone();
                                Callback::from(move |_| clear_error.emit(()))
                            }}
                            aria-label="Close"
                        ></button>
                    </div>
                }
            } else {
                html! {}
            }}

            // Add/Edit Form
            {if *show_add_form {
                html! {
                    <div class="card mb-4">
                        <div class="card-header">
                            <h2 class="h5 mb-0">
                                {if editing.is_some() { "Edit Platform" } else { "Add New Platform" }}
                            </h2>
                        </div>
                        <div class="card-body">
                            <form onsubmit={on_save}>
                                <div class="row g-3">
                                    <div class="col-md-4">
                                        <label for="platform-name" class="form-label">
                                            {"Platform Name"}
                                            <span class="text-danger">{" *"}</span>
                                        </label>
                                        <input
                                            ref={name_input}
                                            type="text"
                                            class="form-control"
                                            id="platform-name"
                                            value={(*form_name).clone()}
                                            oninput={{
                                                let form_name = form_name.clone();
                                                Callback::from(move |e: InputEvent| {
                                                    let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                                    form_name.set(input.value());
                                                })
                                            }}
                                            required={true}
                                        />
                                    </div>
                                    <div class="col-md-4">
                                        <label for="platform-type" class="form-label">
                                            {"Asset Type"}
                                            <span class="text-danger">{" *"}</span>
                                        </label>
                                        <select
                                            class="form-select"
                                            id="platform-type"
                                            onchange={{
                                                let form_asset_type = form_asset_type.clone();
                                                Callback::from(move |e: Event| {
                                                    let select: web_sys::HtmlSelectElement = e.target_unchecked_into();
                                                    let asset_type = match select.value().as_str() {
                                                        "Stock" => AssetType::Stock,
                                                        "Crypto" => AssetType::Crypto,
                                                        "Realestate" => AssetType::Realestate,
                                                        "Pension" => AssetType::Pension,
                                                        "Funds" => AssetType::Funds,
                                                        "Saving" => AssetType::Saving,
                                                        _ => AssetType::Stock,
                                                    };
                                                    form_asset_type.set(asset_type);
                                                })
                                            }}
                                        >
                                            <option value="Stock" selected={*form_asset_type == AssetType::Stock}>{"Stock"}</option>
                                            <option value="Crypto" selected={*form_asset_type == AssetType::Crypto}>{"Cryptocurrency"}</option>
                                            <option value="Realestate" selected={*form_asset_type == AssetType::Realestate}>{"Real Estate"}</option>
                                            <option value="Pension" selected={*form_asset_type == AssetType::Pension}>{"Pension"}</option>
                                            <option value="Funds" selected={*form_asset_type == AssetType::Funds}>{"Funds"}</option>
                                            <option value="Saving" selected={*form_asset_type == AssetType::Saving}>{"Savings Account"}</option>
                                        </select>
                                    </div>
                                    <div class="col-md-4">
                                        <span class="form-label d-block">{"Status"}</span>
                                        <div class="form-check form-switch">
                                            <input
                                                class="form-check-input"
                                                type="checkbox"
                                                id="platform-active"
                                                checked={*form_active}
                                                onchange={{
                                                    let form_active = form_active.clone();
                                                    Callback::from(move |e: Event| {
                                                        let input: web_sys::HtmlInputElement = e.target_unchecked_into();
                                                        form_active.set(input.checked());
                                                    })
                                                }}
                                            />
                                            <label class="form-check-label" for="platform-active">{"Active"}</label>
                                        </div>
                                    </div>
                                </div>
                                <div class="mt-3">
                                    <button type="submit" class="btn btn-primary me-2">
                                        <i class="bi bi-check-circle me-2"></i>
                                        {if editing.is_some() { "Update Platform" } else { "Add Platform" }}
                                    </button>
                                    <button
                                        type="button"
                                        class="btn btn-secondary"
                                        onclick={{
                                            let reset_form = reset_form.clone();
                                            Callback::from(move |_| reset_form.emit(()))
                                        }}
                                    >
                                        {"Cancel"}
                                    </button>
                                </div>
                            </form>
                        </div>
                    </div>
                }
            } else {
                html! {}
            }}

            // Platforms table
            <div class="card">
                <div class="card-header">
                    <h2 class="h5 mb-0" id="platforms-list">
                        {"Platforms"}
                        <small class="text-muted ms-2">
                            {format!("({} total, {} active)", platforms_handle.platforms.len(), platforms_handle.active_platform_names.len())}
                        </small>
                    </h2>
                </div>
                <div class="card-body">
                    <div class="table-responsive" role="region" aria-labelledby="platforms-list" tabindex="0">
                        <table class="table table-hover">
                            <thead>
                                <tr>
                                    <th scope="col">{"Platform Name"}</th>
                                    <th scope="col" class="d-none d-md-table-cell">{"Asset Type"}</th>
                                    <th scope="col" class="d-none d-md-table-cell">{"Status"}</th>
                                    <th scope="col" class="text-end">{"Actions"}</th>
                                </tr>
                            </thead>
                            <tbody>
                                {if platforms_handle.platforms.is_empty() {
                                    html! {
                                        <tr>
                                            <td colspan="4" class="text-center text-muted py-4">
                                                {"No platforms configured. Click 'Add Platform' or 'Reset to Defaults' to get started."}
                                            </td>
                                        </tr>
                                    }
                                } else {
                                    html! {
                                        <>
                                            {for platforms_handle.platforms.iter().map(|platform| {
                                                let platform_clone = platform.clone();
                                                let name_clone = platform.name.clone();

                                                let on_edit_click = {
                                                    let on_edit = on_edit.clone();
                                                    let platform = platform_clone.clone();
                                                    Callback::from(move |_| {
                                                        on_edit.emit(platform.clone());
                                                    })
                                                };

                                                let on_delete_click = {
                                                    let on_delete = on_delete.clone();
                                                    let name = name_clone.clone();
                                                    Callback::from(move |_| {
                                                        on_delete.emit(name.clone());
                                                    })
                                                };

                                                let asset = html! {
                                                    <span class="badge text-wrap badge-neutral">{platform.asset_type.to_string()}</span>
                                                };
                                                let status = html! {
                                                    <span class={classes!("badge", if platform.active { "badge-success" } else { "badge-neutral" })}>
                                                        {if platform.active { "Active" } else { "Inactive" }}
                                                    </span>
                                                };

                                                html! {
                                                    <tr key={platform.name.clone()}>
                                                        <th scope="row" class="platform-name">
                                                            <bdi>{&platform.name}</bdi>
                                                            <div class="d-flex d-md-none flex-wrap gap-1 mt-1">{asset.clone()}{status.clone()}</div>
                                                        </th>
                                                        <td class="d-none d-md-table-cell">{asset}</td>
                                                        <td class="d-none d-md-table-cell">{status}</td>
                                                        <td class="text-end">
                                                            <div class="platform-actions d-flex flex-wrap gap-2 justify-content-end">
                                                                <button
                                                                    type="button"
                                                                    class="btn btn-outline-primary"
                                                                    onclick={on_edit_click}
                                                                    aria-label={format!("Edit {}", platform.name)}
                                                                >
                                                                    {"Edit"}
                                                                </button>
                                                                <button
                                                                    type="button"
                                                                    class="btn btn-outline-danger"
                                                                    onclick={on_delete_click}
                                                                    aria-label={format!("Delete {}", platform.name)}
                                                                >
                                                                    {"Delete"}
                                                                </button>
                                                            </div>
                                                        </td>
                                                    </tr>
                                                }
                                            })}
                                        </>
                                    }
                                }}
                            </tbody>
                        </table>
                    </div>
                </div>
            </div>
        </div>
    }
}
