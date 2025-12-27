use yew::prelude::*;

use crate::hooks::{use_portfolio, UsePortfolioHandle};

#[derive(Clone, PartialEq)]
pub struct PortfolioContextValue {
    pub handle: UsePortfolioHandle,
}

pub type PortfolioContext = PortfolioContextValue;

#[derive(Properties, PartialEq)]
pub struct PortfolioProviderProps {
    #[prop_or_default]
    pub children: Html,
}

#[function_component(PortfolioProvider)]
pub fn portfolio_provider(props: &PortfolioProviderProps) -> Html {
    let handle = use_portfolio();

    let context = PortfolioContextValue {
        handle: handle.clone(),
    };

    html! {
        <ContextProvider<PortfolioContextValue> {context}>
            {props.children.clone()}
        </ContextProvider<PortfolioContextValue>>
    }
}

/// Hook to access portfolio context from any component
#[hook]
pub fn use_portfolio_context() -> PortfolioContext {
    use_context::<PortfolioContextValue>().expect(
        "PortfolioContext not found. Make sure your component is wrapped in a PortfolioProvider.",
    )
}
