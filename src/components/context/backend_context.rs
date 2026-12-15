use wasm_bindgen_futures::spawn_local;
use yew::prelude::*;

use crate::services::backend::{self, BackendPortfolio, Mutation};

pub type Completion = Callback<Result<(), String>>;

#[derive(Clone, PartialEq)]
pub struct BackendContext {
    pub portfolio: BackendPortfolio,
    pub connected: bool,
    pub on_expired: Callback<()>,
    pub mutate: Callback<(Mutation, Completion)>,
}

#[derive(Properties, PartialEq)]
pub struct BackendProviderProps {
    pub initial: BackendPortfolio,
    pub on_expired: Callback<()>,
    pub children: Html,
}

#[function_component(BackendProvider)]
pub fn backend_provider(props: &BackendProviderProps) -> Html {
    let data = use_state(|| props.initial.clone());
    let connected = use_state(|| true);
    let in_flight = use_mut_ref(|| false);
    let mutate = {
        let data = data.clone();
        let in_flight = in_flight.clone();
        let connected = connected.clone();
        let on_expired = props.on_expired.clone();
        Callback::from(move |(mutation, complete): (Mutation, Completion)| {
            if in_flight.replace(true) {
                complete.emit(Err("Another change is saving. Please wait.".into()));
                return;
            }
            let data = data.clone();
            let in_flight = in_flight.clone();
            let connected = connected.clone();
            let on_expired = on_expired.clone();
            spawn_local(async move {
                let result = match backend::write(mutation).await {
                    Ok(()) => match backend::load().await {
                        Ok(updated) => {
                            data.set(updated);
                            connected.set(true);
                            Ok(())
                        }
                        Err(error) => {
                            connected.set(false);
                            if error.signed_out() {
                                on_expired.emit(());
                            }
                            Err("The change was saved. Reload the page to see the updated portfolio.".into())
                        }
                    },
                    Err(error) => {
                        connected.set(
                            error
                                .status
                                .is_some_and(|status| status < 500 && status != 401),
                        );
                        if error.signed_out() {
                            on_expired.emit(());
                        }
                        Err(error.message)
                    }
                };
                in_flight.replace(false);
                complete.emit(result);
            });
        })
    };
    let context = BackendContext {
        portfolio: (*data).clone(),
        connected: *connected,
        on_expired: props.on_expired.clone(),
        mutate,
    };
    html! {
        <ContextProvider<BackendContext> {context}>
            {props.children.clone()}
        </ContextProvider<BackendContext>>
    }
}
