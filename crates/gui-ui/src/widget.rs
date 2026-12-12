//! Widgets: elements that are built *when the tree is built*, not when they are written.
//!
//! A widget is a [`Widget`] (a value describing what you asked for) that turns into an
//! [`Element`] once its place in the tree is known (`gui_widgets::Built` does the wrapping). At that point it can read what its
//! ancestors cascade down ([`WidgetCx`]): font, text size, density, disabled, and anything
//! an ancestor `provide`d. Whatever the caller sets on the widget (`.w(..)`, `.name(..)`,
//! handlers) is laid over what the widget made, so the caller always wins:
//!
//! ```ignore
//! struct Chip { label: String }
//! impl<M: 'static> Widget<M> for Chip {
//!     fn view(self, cx: &WidgetCx) -> Element<M> {
//!         let size = cx.text_size().unwrap_or(14.0);
//!         div().px(2.0).rounded_full().bg(rgb(0x334155)).child(text(self.label).text_size(size))
//!     }
//! }
//! // use it:  Chip { label: "new".into() }.build().w(20.0)   (`gui_widgets::WidgetExt`)
//! ```

use std::any::Any;
use std::rc::Rc;

use gui_core::FontId;

use crate::element::Element;

/// What a widget can know about the place it ends up in.
///
/// `font`, `text_size`, `density` and `disabled` cascade: set on any ancestor (usually the
/// root), they apply below it until a descendant sets its own, which wins for its subtree.
/// `get::<T>()` reads data an ancestor handed down with `Element::provide`.
#[derive(Clone)]
pub struct WidgetCx {
    pub(crate) font: FontId,
    pub(crate) text_size: Option<f32>,
    pub(crate) text_color: Option<gui_core::Color>,
    pub(crate) density: i8,
    pub(crate) disabled: bool,
    pub(crate) ctx: Option<Rc<CtxNode>>,
    pub(crate) id: u64,
}

pub(crate) struct CtxNode {
    value: Rc<dyn Any>,
    parent: Option<Rc<CtxNode>>,
}

impl WidgetCx {
    /// The context at the root of a view: nothing set.
    pub fn root() -> WidgetCx {
        WidgetCx {
            font: FontId::DEFAULT,
            text_size: None,
            text_color: None,
            density: 0,
            disabled: false,
            ctx: None,
            id: 0,
        }
    }

    /// A number that identifies this widget's place in the tree. It is the same on every
    /// rebuild and different for every instance, also for several made by one call site in a
    /// loop (give each an `.id(..)` if the list reorders). Key your own per-widget state by it.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The inherited font.
    pub fn font(&self) -> FontId {
        self.font
    }

    /// The text size set by the nearest ancestor that set one (`.text_size(px)`), if any.
    /// Widgets fall back to their theme's size for the current density.
    pub fn text_size(&self) -> Option<f32> {
        self.text_size
    }

    /// The text color set by the nearest ancestor that set one, if any. Widgets fall back to
    /// the theme's text color.
    pub fn text_color(&self) -> Option<gui_core::Color> {
        self.text_color
    }

    /// Density step, -2 (extra small) ..= 2 (extra large); 0 is the theme's normal size.
    /// Set with `.density(step)` on an ancestor (the widget crate's `.size(Size::Lg)`).
    pub fn density(&self) -> i8 {
        self.density
    }

    /// An ancestor is disabled, so this widget is too.
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// The nearest value of type `T` an ancestor provided (`Element::provide`).
    pub fn get<T: 'static>(&self) -> Option<Rc<T>> {
        let mut at = self.ctx.as_ref();
        while let Some(n) = at {
            if let Ok(v) = n.value.clone().downcast::<T>() {
                return Some(v);
            }
            at = n.parent.as_ref();
        }
        None
    }

    pub(crate) fn push_provided(&mut self, value: Rc<dyn Any>) {
        self.ctx = Some(Rc::new(CtxNode {
            value,
            parent: self.ctx.take(),
        }));
    }
}

/// A widget: describe it with a value, produce its element once the context is known.
///
/// Implement this for your own widgets, then wrap one with `gui_widgets::Built` (its
/// `.build()`) to style it like an element and use it as a child.
pub trait Widget<M>: Sized + 'static {
    /// Produce the element, reading the inherited values from `cx`. Runs once per build,
    /// with the widget's place in the tree already known.
    fn view(self, cx: &WidgetCx) -> Element<M>;
}
