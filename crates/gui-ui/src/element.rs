use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::panic::Location;
use std::rc::Rc;

use gui_core::{
    Color, Icon, Image, ImageFit, KeyEvent, NativeContent, Point, PointerEvent, WindowRole,
};
use gui_style::Animation;
use gui_style::{StyleRefinement, Styled};

/// Event handlers. Key/char/wheel handlers return `None` to let the event bubble up.
pub(crate) struct Handlers<M> {
    pub click: Option<Rc<dyn Fn() -> M>>,
    pub key: Option<Rc<dyn Fn(&KeyEvent) -> Option<M>>>,
    pub chr: Option<Rc<dyn Fn(char) -> Option<M>>>,
    pub wheel: Option<Rc<dyn Fn(f32, f32) -> Option<M>>>,
    pub pointer_down: Option<PointerFn<M>>,
    pub pointer_drag: Option<PointerFn<M>>,
    pub pointer_up: Option<PointerFn<M>>,
    pub pointer_cancel: Option<Rc<dyn Fn() -> Option<M>>>,
}

pub(crate) type PointerFn<M> = Rc<dyn Fn(&PointerEvent) -> Option<M>>;

impl<M> Default for Handlers<M> {
    fn default() -> Self {
        Handlers {
            click: None,
            key: None,
            chr: None,
            wheel: None,
            pointer_down: None,
            pointer_drag: None,
            pointer_up: None,
            pointer_cancel: None,
        }
    }
}

/// Where an overlay goes. Anchored placements follow the element the overlay is attached to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Placement {
    /// under the anchor, left edges aligned; flips above when it would leave the window
    Below,
    /// under the anchor, right edges aligned (menus on the right side of a row)
    BelowEnd,
    /// over the anchor, left edges aligned
    Above,
    /// top-left corner at a window position (context menus); kept inside the window
    At(Point),
    /// centered in the window (dialogs)
    Center,
}

/// A popup layer attached to an element: dropdown list, menu, tooltip, dialog. It is laid out
/// on its own (not inside its parent), drawn on top of everything, and gets pointer events
/// first. Attach with `Element::overlay`.
pub struct Overlay<M> {
    pub(crate) el: Element<M>,
    pub(crate) placement: Placement,
    pub(crate) modal: bool,
    pub(crate) backdrop: Option<Color>,
    pub(crate) on_dismiss: Option<Rc<dyn Fn() -> M>>,
}

impl<M> Overlay<M> {
    pub fn new(el: Element<M>, placement: Placement) -> Self {
        Overlay {
            el,
            placement,
            modal: false,
            backdrop: None,
            on_dismiss: None,
        }
    }

    /// Blocks everything under it (clicks, wheel, Tab), dims the window and traps keyboard
    /// focus inside; focus returns to where it was when the overlay goes away.
    pub fn modal(mut self) -> Self {
        self.modal = true;
        self.backdrop.get_or_insert(Color::BLACK.with_alpha(0.5));
        self
    }

    pub fn backdrop(mut self, c: Color) -> Self {
        self.backdrop = Some(c);
        self
    }

    /// Message for "close me": a press outside the overlay (not on its anchor) or Esc.
    pub fn on_dismiss(self, msg: M) -> Self
    where
        M: Clone + 'static,
    {
        self.on_dismiss_with(move || msg.clone())
    }

    pub fn on_dismiss_with(mut self, f: impl Fn() -> M + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(f));
        self
    }
}

pub(crate) enum Kind {
    Div,
    Text(String),
}

/// Declarative description of one node. Rebuilt on every `view()` call.
///
/// Identity (what keeps hover/focus/animation state attached across rebuilds) is derived
/// from the parent's identity plus either an explicit `.id(..)` or the construction
/// call-site and its occurrence index among siblings. Use `.id(..)` for dynamic lists.
pub struct Element<M> {
    pub(crate) kind: Kind,
    pub(crate) style: StyleRefinement,
    pub(crate) children: Vec<Element<M>>,
    pub(crate) handlers: Handlers<M>,
    pub(crate) id: Option<u64>,
    pub(crate) focus_flag: bool,
    pub(crate) autofocus: bool,
    pub(crate) focus_name: Option<String>,
    pub(crate) disabled: bool,
    pub(crate) overlays: Vec<Overlay<M>>,
    pub(crate) role: Option<WindowRole>,
    pub(crate) native: Option<NativeContent>,
    pub(crate) image: Option<ImageSpec>,
    pub(crate) icon: Option<IconSpec>,
    pub(crate) anim: Option<Animation>,
    pub(crate) exit: Option<Animation>,
    pub(crate) site: &'static Location<'static>,
}

#[track_caller]
pub fn div<M>() -> Element<M> {
    Element::new(Kind::Div, Location::caller())
}

#[track_caller]
pub fn text<M>(s: impl Into<String>) -> Element<M> {
    Element::new(Kind::Text(s.into()), Location::caller())
}

/// An image element: sized to the image unless the style says otherwise.
#[track_caller]
pub fn image<M>(img: Image) -> Element<M> {
    let (w, h) = (img.width as f32, img.height as f32);
    let mut e = Element::new(Kind::Div, Location::caller()).w_px(w).h_px(h);
    e.image = Some(ImageSpec {
        image: img,
        fit: ImageFit::Fill,
        tint: Color::WHITE,
    });
    e
}

/// An SVG icon element: sized to the icon's declared size unless the style says otherwise.
/// It is drawn as a mask in the nearest explicit `.text_color(..)` of itself or an ancestor (so
/// a button's hover color recolors its icon), or in `.icon_color(..)`.
#[track_caller]
pub fn icon<M>(icon: Icon) -> Element<M> {
    let (w, h) = icon.size();
    let mut e = Element::new(Kind::Div, Location::caller()).w_px(w).h_px(h);
    e.icon = Some(IconSpec {
        icon,
        tint: None,
        rotate: 0.0,
    });
    e
}

#[derive(Clone)]
pub(crate) struct IconSpec {
    pub icon: Icon,
    pub tint: Option<Color>,
    pub rotate: f32,
}

#[derive(Clone)]
pub(crate) struct ImageSpec {
    pub image: Image,
    pub fit: ImageFit,
    pub tint: Color,
}

impl<M> Element<M> {
    /// How an `image` fills its box (default: stretch).
    pub fn image_fit(mut self, fit: ImageFit) -> Self {
        if let Some(i) = &mut self.image {
            i.fit = fit;
        }
        self
    }

    /// Color of an `icon` (default: the text color it inherits).
    pub fn icon_color(mut self, c: Color) -> Self {
        if let Some(i) = &mut self.icon {
            i.tint = Some(c);
        }
        self
    }

    /// Rotate an `icon` by `deg` degrees clockwise around its center (a static angle; use
    /// `animate(Animation::spin(..))` to move it).
    pub fn icon_rotate(mut self, deg: f32) -> Self {
        if let Some(i) = &mut self.icon {
            i.rotate = deg;
        }
        self
    }

    /// Play a keyframe animation on this element (see `Animation`). It starts when the
    /// element first appears and restarts when the animation value changes.
    pub fn animate(mut self, a: Animation) -> Self {
        self.anim = Some(a);
        self
    }

    /// Play `a` when this element first appears (a view change that adds it): an alias of
    /// `animate`, named for what it is for. `Animation::fade_in(150.0)`, `slide_in(0.0, 12.0, 200.0)`.
    pub fn enter(self, a: Animation) -> Self {
        self.animate(a)
    }

    /// Play `a` after this element disappears from the view (a conditional child that is no
    /// longer returned): its last frame stays on screen, drawn above the rest, while `a` runs
    /// (`Animation::fade_out(150.0)`, `slide_out(0.0, 12.0, 200.0)`), then goes. It is a
    /// picture only: not clickable, and the space is already given back to its siblings.
    /// The element needs a stable identity for this (`.id(..)` in lists).
    pub fn exit(mut self, a: Animation) -> Self {
        self.exit = Some(a);
        self
    }

    /// Multiply the image by `c` (use alpha to fade it, a color to recolor white icons).
    pub fn image_tint(mut self, c: Color) -> Self {
        if let Some(i) = &mut self.image {
            i.tint = c;
        }
        self
    }

    fn new(kind: Kind, site: &'static Location<'static>) -> Self {
        Element {
            kind,
            style: StyleRefinement::default(),
            children: Vec::new(),
            handlers: Handlers::default(),
            id: None,
            focus_flag: false,
            autofocus: false,
            focus_name: None,
            disabled: false,
            overlays: Vec::new(),
            role: None,
            native: None,
            image: None,
            icon: None,
            anim: None,
            exit: None,
            site,
        }
    }

    pub fn child(mut self, c: Element<M>) -> Self {
        self.children.push(c);
        self
    }

    pub fn children(mut self, cs: impl IntoIterator<Item = Element<M>>) -> Self {
        self.children.extend(cs);
        self
    }

    /// What this element means to the window frame (frameless windows only): a `Drag` region
    /// moves the window, the others are the caption buttons. Elements with their own handlers
    /// inside a drag region (a search box in the titlebar) stay normal clickable client area.
    pub fn window_role(mut self, role: WindowRole) -> Self {
        self.role = Some(role);
        self
    }

    /// Shorthand for `window_role(WindowRole::Drag)`.
    pub fn window_drag(self) -> Self {
        self.window_role(WindowRole::Drag)
    }

    /// Make this element the placeholder of a native view (an embedded web page): the box
    /// is laid out like any other, and the platform puts the view over it. See
    /// `NativeView` for the limits of native views.
    pub fn native_view(mut self, content: NativeContent) -> Self {
        self.native = Some(content);
        self
    }

    /// Run `js` in every page of this named web view before the page's own scripts (like
    /// Tauri's `initialization_script`), after the `window.ipc` bridge is defined. Fixed when
    /// the view is created; no effect on other elements.
    pub fn web_init_script(mut self, js: impl Into<String>) -> Self {
        if let Some(NativeContent::Web { options, .. }) = &mut self.native {
            options.scripts.push(js.into());
        }
        self
    }

    /// Only pages (and frames) from these origins get `window.ipc` (`"https://app.example"`;
    /// a `data:` URL is `"null"`). Without any, every top-level page gets it and iframes never
    /// do. Fixed when the view is created.
    ///
    /// This is enforced inside the page by the injected script, which protects the app from
    /// third-party frames and navigations to other sites; Rust still treats every message
    /// as untrusted input.
    pub fn web_allow_origin(mut self, origin: impl Into<String>) -> Self {
        if let Some(NativeContent::Web { options, .. }) = &mut self.native {
            options.allowed_origins.push(origin.into());
        }
        self
    }

    /// Hide the browser's right-click menu in this web view. Fixed at creation.
    pub fn web_no_context_menu(mut self) -> Self {
        if let Some(NativeContent::Web { options, .. }) = &mut self.native {
            options.no_context_menu = true;
        }
        self
    }

    /// Cancel navigations to origins other than the view's own URL and these (repeatable;
    /// `WebEvent::Blocked` reports them).
    pub fn web_allow_navigation(mut self, origin: impl Into<String>) -> Self {
        if let Some(NativeContent::Web { options, .. }) = &mut self.native {
            options.allowed_navigation.push(origin.into());
        }
        self
    }

    /// Force the browser's developer tools on or off (default: on in debug builds only).
    pub fn web_dev_tools(mut self, on: bool) -> Self {
        if let Some(NativeContent::Web { options, .. }) = &mut self.native {
            options.dev_tools = Some(on);
        }
        self
    }

    /// Set every web view option at once (see `WebOptions` for the locked-down defaults).
    pub fn web_options(mut self, o: gui_core::WebOptions) -> Self {
        if let Some(NativeContent::Web { options, .. }) = &mut self.native {
            *options = o;
        }
        self
    }

    /// Attach an overlay (see `Overlay`). Anchored placements use this element's box.
    pub fn overlay(mut self, o: Overlay<M>) -> Self {
        self.overlays.push(o);
        self
    }

    /// `overlay` when `open`; handy for `popup.overlay_if(state.open, || ...)`.
    pub fn overlay_if(self, open: bool, f: impl FnOnce() -> Overlay<M>) -> Self {
        if open { self.overlay(f()) } else { self }
    }

    /// Explicit identity, e.g. `.id(("todo", item.id))`. Keep unique among siblings.
    pub fn id(mut self, id: impl Hash) -> Self {
        let mut h = DefaultHasher::new();
        id.hash(&mut h);
        self.id = Some(h.finish());
        self
    }

    /// Make this element a Tab stop / click-to-focus target. Elements with a click, key or
    /// char handler are focusable already.
    /// Take keyboard focus when this element appears in the view: the first frame, when a
    /// conditional child is added, or when it becomes `true` after being `false`. While it
    /// stays `true` and on screen, focus is left alone. The element must be focusable (inputs
    /// and anything clickable are).
    pub fn autofocus(mut self, on: bool) -> Self {
        self.autofocus = on;
        self
    }

    /// A name for `set_focus(name)`, which moves keyboard focus here from `update`.
    pub fn focus_name(mut self, name: impl Into<String>) -> Self {
        self.focus_name = Some(name.into());
        self
    }

    pub fn focusable(mut self) -> Self {
        self.focus_flag = true;
        self
    }

    /// A disabled element (and its descendants) gets no events and is skipped by Tab;
    /// it takes the `.when_disabled(..)` style layer.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Shortcut: emit a clone of `msg` when clicked (mouse down + up inside the element,
    /// or Enter/Space while focused).
    pub fn on_click(self, msg: M) -> Self
    where
        M: Clone + 'static,
    {
        self.on_click_with(move || msg.clone())
    }

    /// Emit whatever `f` returns when clicked. No `Clone` needed on the message.
    pub fn on_click_with(mut self, f: impl Fn() -> M + 'static) -> Self {
        self.handlers.click = Some(Rc::new(f));
        self
    }

    /// Key press on this element when focused (or bubbling from a focused descendant).
    /// With nothing focused, keys go to the root element. Return `None` to pass it on.
    pub fn on_key_down(mut self, f: impl Fn(&KeyEvent) -> Option<M> + 'static) -> Self {
        self.handlers.key = Some(Rc::new(f));
        self
    }

    /// Typed text, same routing as `on_key_down`.
    pub fn on_char(mut self, f: impl Fn(char) -> Option<M> + 'static) -> Self {
        self.handlers.chr = Some(Rc::new(f));
        self
    }

    /// Left button pressed on this element. The element then *captures* the pointer: it
    /// receives every move (`on_pointer_drag`) and the release (`on_pointer_up`) even when the
    /// pointer leaves the element or the window, until release, Esc or window focus loss.
    /// The deepest element under the pointer that has any pointer handler captures.
    pub fn on_pointer_down(mut self, f: impl Fn(&PointerEvent) -> Option<M> + 'static) -> Self {
        self.handlers.pointer_down = Some(Rc::new(f));
        self
    }

    /// Pointer moved while this element holds the capture.
    pub fn on_pointer_drag(mut self, f: impl Fn(&PointerEvent) -> Option<M> + 'static) -> Self {
        self.handlers.pointer_drag = Some(Rc::new(f));
        self
    }

    /// Button released while this element holds the capture (anywhere on screen).
    pub fn on_pointer_up(mut self, f: impl Fn(&PointerEvent) -> Option<M> + 'static) -> Self {
        self.handlers.pointer_up = Some(Rc::new(f));
        self
    }

    /// The capture was aborted (Esc, window lost focus) instead of released: undo any preview.
    pub fn on_pointer_cancel(mut self, f: impl Fn() -> Option<M> + 'static) -> Self {
        self.handlers.pointer_cancel = Some(Rc::new(f));
        self
    }

    /// Wheel over this element (or bubbling from a descendant): `f(dx, dy)` in notches.
    pub fn on_wheel(mut self, f: impl Fn(f32, f32) -> Option<M> + 'static) -> Self {
        self.handlers.wheel = Some(Rc::new(f));
        self
    }
}

impl<M> Styled for Element<M> {
    fn style_mut(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}
