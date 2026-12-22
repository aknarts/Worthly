use yew::prelude::*;

use crate::hooks::use_platforms;
use crate::models::{AssetType, PlatformConfig};
use crate::services::backend::PlatformChange;

#[function_component(Platforms)]
pub fn platforms() -> Html {
    let platforms_handle = use_platforms();
    let editing = use_state(|| None::<PlatformConfig>);
    let show_add_form = use_state(|| false);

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
            <header class="platform-toolbar d-flex flex-wrap justify-content-between align-items-center gap-3 mb-4">
                <h1 class="mb-0">{"Platform Management"}</h1>
                <div class="d-flex flex-wrap gap-2">
                    <button
                        type="button"
                        class="btn btn-outline-secondary"
                        onclick={on_reset_defaults}
                        title="Reset to default platforms"
                    >
                        {"Reset to Defaults"}
                    </button>
                    <button
                        type="button"
                        class="btn btn-primary"
                        onclick={on_add_click}
                    >
                        {"Add Platform"}
                    </button>
                </div>
            </header>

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
                            <h5 class="mb-0">
                                {if editing.is_some() { "Edit Platform" } else { "Add New Platform" }}
                            </h5>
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
                                        <label for="platform-active" class="form-label">{"Status"}</label>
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
                                            <label class="form-check-label" for="platform-active">
                                                {if *form_active { "Active" } else { "Inactive" }}
                                            </label>
                                        </div>
                                    </div>
                                </div>
                                <div class="d-flex flex-wrap gap-2 mt-3">
                                    <button type="submit" class="btn btn-primary">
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
                    <h5 class="mb-0">
                        {"Platforms"}
                        <small class="text-muted ms-2">
                            {format!("({} total, {} active)", platforms_handle.platforms.len(), platforms_handle.active_platform_names.len())}
                        </small>
                    </h5>
                </div>
                <div class="card-body">
                    <div class="table-responsive" tabindex="0" role="region" aria-label="Platforms">
                        <table class="table table-hover align-middle records-table" role="table">
                            <thead role="rowgroup">
                                <tr role="row">
                                    <th scope="col" role="columnheader">{"Platform Name"}</th>
                                    <th scope="col" role="columnheader">{"Asset Type"}</th>
                                    <th scope="col" role="columnheader">{"Status"}</th>
                                    <th scope="col" role="columnheader" class="text-end">{"Actions"}</th>
                                </tr>
                            </thead>
                            <tbody role="rowgroup">
                                {if platforms_handle.platforms.is_empty() {
                                    html! {
                                        <tr role="row">
                                            <td role="cell" colspan="4" class="text-center text-muted py-4">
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

                                                html! {
                                                    <tr key={platform.name.clone()} role="row" class="record-row">
                                                        <th scope="row" role="rowheader" class="record-title">{&platform.name}</th>
                                                        <td role="cell">
                                                            <span class="badge bg-secondary">
                                                                {platform.asset_type.to_string()}
                                                            </span>
                                                        </td>
                                                        <td role="cell">
                                                            {if platform.active {
                                                                html! {
                                                                    <span class="badge bg-success">
                                                                        <i class="bi bi-check-circle me-1"></i>
                                                                        {"Active"}
                                                                    </span>
                                                                }
                                                            } else {
                                                                html! {
                                                                    <span class="badge bg-secondary">
                                                                        <i class="bi bi-dash-circle me-1"></i>
                                                                        {"Inactive"}
                                                                    </span>
                                                                }
                                                            }}
                                                        </td>
                                                        <td role="cell" class="record-actions text-end">
                                                            <div class="d-flex flex-wrap gap-2 justify-content-md-end">
                                                                <button
                                                                    type="button"
                                                                    class="btn btn-sm btn-outline-primary"
                                                                    onclick={on_edit_click}
                                                                    aria-label={format!("Edit {}", platform.name)}
                                                                >
                                                                    {"Edit"}
                                                                </button>
                                                                <button
                                                                    type="button"
                                                                    class="btn btn-sm btn-outline-danger"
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
