use yew::prelude::*;

use crate::components::context::backend_context::{BackendContext, Completion};
use crate::models::PlatformConfig;
use crate::services::{
    backend::{Mutation, PlatformChange},
    PlatformService,
};

#[hook]
pub fn use_platforms() -> UsePlatformsHandle {
    let backend = use_context::<BackendContext>();
    let local = use_state(|| {
        if backend.is_some() {
            Vec::new()
        } else {
            PlatformService::load()
        }
    });
    let error = use_state(|| None::<String>);
    let change = {
        let local = local.clone();
        let error = error.clone();
        let backend = backend.clone();
        Callback::from(move |(action, complete): (PlatformChange, Completion)| {
            let error = error.clone();
            let finish = Callback::from(move |result: Result<(), String>| {
                error.set(result.as_ref().err().cloned());
                complete.emit(result);
            });
            if let Some(backend) = &backend {
                backend.mutate.emit((Mutation::Platforms(action), finish));
            } else {
                match local_change(action) {
                    Ok(platforms) => {
                        local.set(platforms);
                        finish.emit(Ok(()));
                    }
                    Err(error) => finish.emit(Err(error)),
                }
            }
        })
    };
    let platforms = backend.as_ref().map_or_else(
        || (*local).clone(),
        |backend| backend.portfolio.platforms.clone(),
    );
    let active_platform_names = platforms
        .iter()
        .filter(|platform| platform.active)
        .map(|platform| platform.name.clone())
        .collect();
    UsePlatformsHandle {
        platforms,
        active_platform_names,
        connected_mode: backend.is_some(),
        error: (*error).clone(),
        change,
        clear_error: Callback::from(move |_| error.set(None)),
    }
}

fn local_change(action: PlatformChange) -> Result<Vec<PlatformConfig>, String> {
    let require_unique = |name: &str| {
        if PlatformService::exists(name) {
            Err(format!("Platform '{}' already exists", name))
        } else {
            Ok(())
        }
    };
    match action {
        PlatformChange::Add { platform } => {
            require_unique(&platform.name)?;
            Ok(PlatformService::add(platform))
        }
        PlatformChange::Update { name, platform } => {
            if name != platform.name {
                require_unique(&platform.name)?;
            }
            PlatformService::update(&name, platform)
        }
        PlatformChange::Delete { name } => PlatformService::delete(&name),
        PlatformChange::Reset { .. } => Ok(PlatformService::reset_to_defaults()),
    }
}

#[derive(Clone, PartialEq)]
pub struct UsePlatformsHandle {
    pub platforms: Vec<PlatformConfig>,
    pub active_platform_names: Vec<String>,
    pub connected_mode: bool,
    pub error: Option<String>,
    pub change: Callback<(PlatformChange, Completion)>,
    pub clear_error: Callback<()>,
}
