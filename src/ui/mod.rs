pub mod add_view;
pub mod alerts_view;
pub mod app;
pub mod fridge_view;
pub mod groceries_view;
pub mod icons;
pub mod recipes_view;
pub mod settings_view;
pub mod theme;

pub use app::App;

/// Mirrors the cached Dioxus Native 0.8 prelude without uncached optional crates.
pub mod prelude {
    pub use dioxus_document::{self as document, Title};
    pub use dioxus_hooks::*;
    pub use dioxus_html::elements::prelude::*;
    pub use dioxus_html::{
        self, GlobalAttributesExtension, SvgAttributesExtension, events::*, extensions::*, html,
        traits::*,
    };
    pub use dioxus_signals::{self, *};
    pub use dioxus_vdom::{
        self, Callback, Component, Element, Event, EventHandler, Fragment, HasAttributes,
        IntoDynNode, RenderError, VNode, consume_context, provide_context, spawn,
        try_consume_context, use_hook,
    };
    #[allow(deprecated)]
    pub use dioxus_vdom_macro::{Props, component, rsx};
}
