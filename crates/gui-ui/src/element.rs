use std::any::Any;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::panic::Location;
use std::rc::Rc;

use gui_core::{
    AuxEvent, Color, DrawCmd, Icon, Image, ImageFit, KeyEvent, NativeContent, Point, PointerEvent,
    Rect, WindowRole,
};
use gui_style::Animation;

use crate::widget::WidgetCx;
use gui_style::px;
use gui_style::{StateStyle, StyleRefinement, Styled};

/// Event handlers. Key/char/wheel handlers return `None` to let the event bubble up.
pub(crate) struct Handlers<M> {
    pub click: Option<Rc<dyn Fn() -> Option<M>>>,
    pub key: Option<Rc<dyn Fn(&KeyEvent) -> Option<M>>>,
    pub chr: Option<Rc<dyn Fn(char) -> Option<M>>>,
    pub wheel: Option<Rc<dyn Fn(f32, f32) -> Option<M>>>,
    pub wheel_raw: Option<Rc<dyn Fn(f32, f32) -> bool>>,
    pub pointer_down: Option<PointerFn<M>>,
    pub pointer_drag: Option<PointerFn<M>>,
    pub pointer_up: Option<PointerFn<M>>,
    pub pointer_cancel: Option<Rc<dyn Fn() -> Option<M>>>,
    pub mouse_enter: Option<Rc<dyn Fn() -> Option<M>>>,
    pub mouse_leave: Option<Rc<dyn Fn() -> Option<M>>>,
    pub mouse_move: Option<PointerFn<M>>,
    pub aux: Option<Rc<dyn Fn(&AuxEvent) -> Option<M>>>,
}

/// A self-contained add-on that wires itself onto an element: it sets the element's painter
/// and handlers ([`Element::paint_with`], `on_pointer_*`, `on_wheel`, `on_key_down`, ...) and
/// keeps its own state, so the app model holds only a handle to it. It talks to the host
/// through callbacks the host gave it, each returning the `M` to deliver (or `None`).
///
/// Use it with [`Element::plug`]: `div().size(full()).plug(editor.view())`.
pub trait Plugin<M> {
    /// Wire onto `el` and return it. `el` is the host's element, with its own style.
    fn attach(self, el: Element<M>) -> Element<M>;
}

/// Custom painting: gets the element's box (window space, logical px) and appends draw commands.
/// Returns `true` to be called again next frame (an animation in progress).
pub(crate) type Painter = Rc<dyn Fn(Rect, &mut Vec<DrawCmd>) -> bool>;

pub(crate) type PointerFn<M> = Rc<dyn Fn(&PointerEvent) -> Option<M>>;

impl<M> Default for Handlers<M> {
    fn default() -> Self {
        Handlers {
            click: None,
            key: None,
            chr: None,
            wheel: None,
            wheel_raw: None,
            aux: None,
            pointer_down: None,
            pointer_drag: None,
            pointer_up: None,
            pointer_cancel: None,
            mouse_enter: None,
            mouse_leave: None,
            mouse_move: None,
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
    /// anchored in the window: `(x, y)` is 0.0 (left / top) .. 1.0 (right / bottom), the
    /// third value the distance kept from the window edges. `Aligned(1.0, 1.0, 16.0)` is the
    /// bottom-right corner (toasts), `Aligned(0.5, 0.0, 12.0)` the top center.
    Aligned(f32, f32, f32),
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
    /// An overlay showing `el` at `placement`, non-modal and with no backdrop.
    pub fn new(el: impl Into<Element<M>>, placement: Placement) -> Self {
        Overlay {
            el: el.into(),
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

    /// Color of the layer dimming the window behind the overlay (`modal` defaults it to 50% black).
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

    /// Like `on_dismiss`, for messages that are not `Clone`: `f` builds the message each time.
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
/// When a `style_of` rule is active, judged on the element that carries the rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// the pointer is over the element (or something inside it)
    Hover,
    /// the element is pressed
    Active,
    /// the element has keyboard focus
    Focus,
}

/// A style laid over the element named `target` while `on` holds for the element carrying it.
#[derive(Clone, Debug)]
pub(crate) struct Remote {
    pub(crate) target: String,
    pub(crate) on: Trigger,
    pub(crate) style: StyleRefinement,
}

pub(crate) type Component<M> = Box<dyn FnOnce(&WidgetCx) -> Element<M>>;

/// A node of the view tree: a container, text, image or widget, with its style and event handlers.
/// Build one with `div()` / `text(..)` and chain the styling and handler methods; `M` is the app's message type.
pub struct Element<M> {
    pub(crate) kind: Kind,
    pub(crate) style: StyleRefinement,
    pub(crate) children: Vec<Element<M>>,
    pub(crate) handlers: Handlers<M>,
    pub(crate) id: Option<u64>,
    pub(crate) focus_flag: bool,
    pub(crate) autofocus: bool,
    pub(crate) click_through: bool,
    pub(crate) own_keys: bool,
    pub(crate) painter: Option<Painter>,
    pub(crate) focus_name: Option<String>,
    pub(crate) remote: Vec<Remote>,
    pub(crate) hotkeys: Vec<gui_core::Hotkey>,
    pub(crate) tooltip: Option<Rc<str>>,
    pub(crate) effect: Option<gui_core::fx::Effect>,
    pub(crate) effect_click: bool,
    /// `effect_on_change`: hash of the watched value; the effect plays when it changes
    pub(crate) effect_change: Option<u64>,
    pub(crate) track_click: bool,
    pub(crate) scroll_edge: Option<(gui_core::Color, f32)>,
    pub(crate) disabled: bool,
    pub(crate) overlays: Vec<Overlay<M>>,
    pub(crate) role: Option<WindowRole>,
    pub(crate) native: Option<NativeContent>,
    pub(crate) image: Option<ImageSpec>,
    pub(crate) icon: Option<IconSpec>,
    pub(crate) anim: Option<Animation>,
    pub(crate) anim_name: Option<String>,
    pub(crate) anim_manual: bool,
    pub(crate) anim_once: bool,
    pub(crate) auto_layout: Option<f32>,
    pub(crate) exit: Option<Animation>,
    pub(crate) exit_space: gui_style::ExitSpace,
    pub(crate) virt: Option<VirtSpec<M>>,
    /// built when the tree is (see `component`)
    pub(crate) component: Option<Component<M>>,
    /// values for descendant widgets (`provide`)
    pub(crate) provides: Vec<Rc<dyn Any>>,
    pub(crate) site: &'static Location<'static>,
}

/// What a virtualized list / grid needs: how many cells, their size, and how to make one.
pub(crate) struct VirtSpec<M> {
    pub count: usize,
    /// `None`: one column as wide as the box (a list)
    pub item_w: Option<f32>,
    pub item_h: f32,
    /// list only: the height of each row (replaces `item_h`)
    pub heights: Option<Rc<dyn Fn(usize) -> f32>>,
    pub gap: (f32, f32),
    /// rows built beyond the visible ones on each side
    pub overscan: usize,
    /// grid: widen the cells so each row fills the box exactly
    pub stretch: bool,
    pub build: Rc<dyn Fn(usize) -> Element<M>>,
    /// the cell the keyboard cursor is on (app state; `None` = none yet)
    pub active: Option<usize>,
    pub on_active: Option<Rc<dyn Fn(usize) -> M>>,
    pub on_activate: Option<Rc<dyn Fn(usize) -> M>>,
}

/// An element made when the tree is built, with the inherited values (`WidgetCx`) known:
/// the way to write a widget as a plain function. What the caller sets on the returned
/// element (`.w(..)`, `.name(..)`, handlers) is laid over what `f` makes.
///
/// ```ignore
/// fn badge<M: 'static>(label: &'static str) -> Element<M> {
///     component(move |cx| {
///         let size = cx.text_size().unwrap_or(13.0);
///         div().px(2.0).rounded_full().child(text(label).text_size(size))
///     })
/// }
/// ```
#[track_caller]
pub fn component<M>(f: impl FnOnce(&WidgetCx) -> Element<M> + 'static) -> Element<M> {
    Element::new(Kind::Div, Location::caller()).with_component(f)
}

/// A scrolling list of `count` equally tall rows (`item_h` logical px) of which only the
/// visible ones exist: `build(i)` is called for the rows on screen (and a couple beyond), as the
/// scroll position changes, never for the other thousands. Size it like any element
/// (`.h(..)` / `.flex_1()`); it scrolls vertically by itself (wheel, keys, touch pad).
///
/// Rows get a fixed height and the full width; don't set those yourself. `build` runs outside
/// `view()`, so cache whatever is expensive to make (decoded images) in your app state and
/// clone it in (or use `virtual_list_with`). Rows may hold overlays (menus, popovers, tooltips),
/// and may differ in height: `.row_heights(..)`.
#[track_caller]
pub fn virtual_list<M>(
    count: usize,
    item_h: f32,
    build: impl Fn(usize) -> Element<M> + 'static,
) -> Element<M> {
    virtual_cells(count, None, item_h, Rc::new(build), Location::caller())
}

/// [`virtual_list`] for an app whose rows need data that cannot be borrowed from `self` (the
/// build closure outlives `view()`): pass it a snapshot, a cheap `Clone` value you make in `view()`
/// (an `Rc`, a few handles, a tuple of them), and `build` gets it by reference.
///
/// ```ignore
/// let snap = (self.icons.clone(), self.chats.clone());          // Rc clones: pointer copies
/// virtual_list_with(snap, snap.1.len(), 48.0, |(icons, chats), i| row(icons, &chats[i]))
/// ```
#[track_caller]
pub fn virtual_list_with<S: 'static, M>(
    snapshot: S,
    count: usize,
    item_h: f32,
    build: impl Fn(&S, usize) -> Element<M> + 'static,
) -> Element<M> {
    virtual_cells(
        count,
        None,
        item_h,
        Rc::new(move |i| build(&snapshot, i)),
        Location::caller(),
    )
}

/// Like `virtual_list`, laid out as a grid of `item_w` x `item_h` cells (logical px) with as
/// many columns as fit the width; the last row may be partly empty. `.cell_gap(x, y)` spaces
/// the cells, `.cell_stretch(true)` widens them so rows fill the width.
#[track_caller]
pub fn virtual_grid<M>(
    count: usize,
    item_w: f32,
    item_h: f32,
    build: impl Fn(usize) -> Element<M> + 'static,
) -> Element<M> {
    virtual_cells(
        count,
        Some(item_w.max(1.0)),
        item_h,
        Rc::new(build),
        Location::caller(),
    )
}

fn virtual_cells<M>(
    count: usize,
    item_w: Option<f32>,
    item_h: f32,
    build: Rc<dyn Fn(usize) -> Element<M>>,
    site: &'static Location<'static>,
) -> Element<M> {
    let mut e = Element::new(Kind::Div, site).overflow_y_scroll();
    e.virt = Some(VirtSpec {
        count,
        item_w,
        item_h: item_h.max(1.0),
        heights: None,
        gap: (0.0, 0.0),
        overscan: 2,
        stretch: false,
        build,
        active: None,
        on_active: None,
        on_activate: None,
    });
    e
}

/// An empty flex container; style it and add children with the builder methods.
#[track_caller]
pub fn div<M>() -> Element<M> {
    Element::new(Kind::Div, Location::caller())
}

/// A text element showing `s`; font, size and color cascade from its ancestors unless set.
#[track_caller]
pub fn text<M>(s: impl Into<String>) -> Element<M> {
    Element::new(Kind::Text(s.into()), Location::caller())
}

/// An image element: sized to the image unless the style says otherwise.
#[track_caller]
pub fn image<M>(img: Image) -> Element<M> {
    let (w, h) = (img.width as f32, img.height as f32);
    let mut e = Element::new(Kind::Div, Location::caller())
        .w(px(w))
        .h(px(h));
    e.image = Some(ImageSpec {
        image: img,
        fit: ImageFit::Fill,
        tint: Color::WHITE,
    });
    e
}

/// An SVG icon element: sized to the icon's declared size unless the style says otherwise.
/// It is drawn as a mask in the nearest explicit `.text_color(..)` of itself or an ancestor (so
/// a button's hover color recolors its icon), or in `.tint(..)`.
#[track_caller]
pub fn icon<M>(icon: Icon) -> Element<M> {
    let (w, h) = icon.size();
    let mut e = Element::new(Kind::Div, Location::caller())
        .w(px(w))
        .h(px(h));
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

    /// Size the image by its own proportions: the height follows the width (a fixed `w(..)`,
    /// `w_frac(..)` or a stretch) so it never needs a hand-computed height:
    /// `image(img).w(frac(0.8)).keep_aspect()`.
    pub fn keep_aspect(mut self) -> Self {
        if let Some(i) = &self.image {
            let (w, h) = (i.image.width as f32, i.image.height as f32);
            if w > 0.0 && h > 0.0 {
                self.style.aspect_ratio = Some(w / h);
                self.style.height = Some(gui_style::Length::Auto);
            }
        }
        self
    }

    /// Tint of an `icon` or an `image`. An icon defaults to the text color it inherits; an image
    /// is multiplied by `c` (use alpha to fade it, a color to recolor a white icon image).
    pub fn tint(mut self, c: Color) -> Self {
        if let Some(i) = &mut self.icon {
            i.tint = Some(c);
        }
        if let Some(i) = &mut self.image {
            i.tint = c;
        }
        self
    }

    /// Rotate an `icon` by `deg` degrees clockwise around its center (a static angle; use
    /// `animate(Animation::spin(..))` to keep it turning, or the style `.rotate(deg)` with
    /// `.transition(ms)` to turn it smoothly between two angles).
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

    /// Like `animate`, but it does not start by itself: it waits for
    /// `gui_ui::animation(name).start()` (or `.restart()`), and `stop()` / `pause()` / `resume()`
    /// control it from then on. Needs a `name`.
    pub fn animate_manual(mut self, name: impl Into<String>, a: Animation) -> Self {
        self.anim = Some(a);
        self.anim_name = Some(name.into());
        self.anim_manual = true;
        self
    }

    /// Name an `animate`d element so `gui_ui::animation(name)` can stop, pause and restart it.
    pub fn anim_name(mut self, name: impl Into<String>) -> Self {
        self.anim_name = Some(name.into());
        self
    }

    /// Every direct child glides to its new place when the layout changes (a sibling was
    /// added, removed or resized, the window changed): `layout_transition(ms)` for all of them
    /// at once. Children keep their own `layout_transition` if they set one; the curve is this
    /// element's `.ease(..)`. Give children `.id(..)` in dynamic lists so they keep their
    /// identity.
    pub fn children_transition(mut self, ms: f32) -> Self {
        self.auto_layout = Some(ms);
        self
    }

    /// Play `a` when this element first appears (a view change that adds it): an alias of
    /// `animate`, named for what it is for. `Animation::fade_in(150.0)`, `slide_in(0.0, 12.0, 200.0)`.
    pub fn enter(self, a: Animation) -> Self {
        self.animate(a)
    }

    /// Like `enter`, but plays only the first time this element (by its `.id(..)`) appears
    /// in the window: a cell of a virtual list or grid that scrolls out and back in does
    /// not replay it. Give such cells an `.id(..)` from the item they show, so a different
    /// item at the same position plays it again.
    pub fn enter_once(mut self, a: Animation) -> Self {
        self.anim_once = true;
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

    /// What the removed element's place does while its `exit` plays. By default siblings
    /// close the gap at once; `ExitSpace::Hold` keeps the space until the exit ends, and
    /// `ExitSpace::Collapse` shrinks it away along the parent's direction so the neighbours
    /// slide together (list items).
    pub fn exit_space(mut self, s: gui_style::ExitSpace) -> Self {
        self.exit_space = s;
        self
    }

    /// Give the rows of a `virtual_list` **different heights**: `height_of(i)` (logical px) says
    /// how tall row `i` is, and is asked for every row whenever the view is rebuilt, so keep it
    /// cheap (a lookup in a `Vec`, a line count times a line height; fine up to a few hundred
    /// thousand rows). The total height, the scrollbar and keyboard paging follow the real
    /// heights. Rows are found by binary search, so scrolling costs what a fixed-height list does.
    /// The `item_h` given to `virtual_list` is then only a fallback. A grid has one cell size.
    ///
    /// ```ignore
    /// virtual_list(self.msgs.len(), 28.0, |i| row(i)).row_heights({ let h = self.heights.clone(); move |i| h[i] })
    /// ```
    pub fn row_heights(mut self, height_of: impl Fn(usize) -> f32 + 'static) -> Self {
        if let Some(v) = &mut self.virt {
            v.heights = Some(Rc::new(height_of));
        }
        self
    }

    /// `virtual_list` / `virtual_grid`: space between the cells, logical px.
    pub fn cell_gap(mut self, x: f32, y: f32) -> Self {
        if let Some(v) = &mut self.virt {
            v.gap = (x.max(0.0), y.max(0.0));
        }
        self
    }

    /// Virtual list / grid: the cell the keyboard cursor is on. The app owns it: arrow keys
    /// (when the list has focus or `Action::nav` targets it) ask for a new one through
    /// `on_cell_active`. Changing it scrolls the cell into view.
    pub fn active_cell(mut self, index: Option<usize>) -> Self {
        if let Some(v) = &mut self.virt {
            v.active = index;
        }
        self
    }

    /// Virtual list / grid: the keyboard wants the cursor on cell `i` (arrows, PageUp/Down,
    /// Home/End). Store it and pass it back with `active_cell`. Give the list `.focusable()`
    /// so clicking it focuses it.
    pub fn on_cell_active(mut self, f: impl Fn(usize) -> M + 'static) -> Self {
        if let Some(v) = &mut self.virt {
            v.on_active = Some(Rc::new(f));
        }
        self
    }

    /// Virtual list / grid: Enter (or `Action::press` on the list) with the cursor on cell `i`.
    pub fn on_cell_activate(mut self, f: impl Fn(usize) -> M + 'static) -> Self {
        if let Some(v) = &mut self.virt {
            v.on_activate = Some(Rc::new(f));
        }
        self
    }

    /// `virtual_grid`: widen the cells so every row fills the width.
    pub fn cell_stretch(mut self, on: bool) -> Self {
        if let Some(v) = &mut self.virt {
            v.stretch = on;
        }
        self
    }

    /// `virtual_list` / `virtual_grid`: rows built above and below the visible ones (default
    /// 2). More makes fast scrolling safer and rebuilds rarer, at a cost per rebuild.
    pub fn overscan(mut self, rows: usize) -> Self {
        if let Some(v) = &mut self.virt {
            v.overscan = rows;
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
            click_through: false,
            own_keys: false,
            painter: None,
            focus_name: None,
            remote: Vec::new(),
            hotkeys: Vec::new(),
            tooltip: None,
            effect: None,
            effect_click: false,
            effect_change: None,
            track_click: false,
            scroll_edge: None,
            disabled: false,
            overlays: Vec::new(),
            role: None,
            native: None,
            image: None,
            icon: None,
            anim: None,
            anim_name: None,
            anim_manual: false,
            anim_once: false,
            auto_layout: None,
            exit: None,
            exit_space: gui_style::ExitSpace::Release,
            virt: None,
            component: None,
            provides: Vec::new(),
            site,
        }
    }

    /// Add a child. Anything that converts into an `Element` works (widgets included).
    pub fn child(mut self, c: impl Into<Element<M>>) -> Self {
        self.children.push(c.into());
        self
    }

    /// Add several children.
    pub fn children<C: Into<Element<M>>>(mut self, cs: impl IntoIterator<Item = C>) -> Self {
        self.children.extend(cs.into_iter().map(Into::into));
        self
    }

    /// Hand `value` to every widget below this element: they read it with
    /// `cx.get::<T>()`. The nearest provider of a type wins.
    pub fn provide<T: 'static>(mut self, value: T) -> Self {
        self.provides.push(Rc::new(value));
        self
    }

    /// Turn this element into a component: `f` makes the real element when the tree is built,
    /// with the inherited values in hand, and what is set on `self` (style, name, handlers,
    /// children, ...) is laid over it, so the caller's choices win.
    pub fn with_component(mut self, f: impl FnOnce(&WidgetCx) -> Element<M> + 'static) -> Self {
        self.component = Some(Box::new(f));
        self
    }

    /// `self` is what the caller set, `inner` what the widget made: one element, with the
    /// caller's identity and the caller's values winning.
    pub(crate) fn merge_over(self, mut inner: Element<M>) -> Element<M> {
        let o = self;
        inner.style.overlay(&o.style);
        inner.children.extend(o.children);
        macro_rules! over {
            ($($f:ident),*) => { $( if o.handlers.$f.is_some() { inner.handlers.$f = o.handlers.$f; } )* };
        }
        over!(
            click,
            key,
            chr,
            wheel,
            wheel_raw,
            pointer_down,
            pointer_drag,
            pointer_up,
            pointer_cancel,
            mouse_enter,
            mouse_leave,
            mouse_move,
            aux
        );
        inner.id = o.id;
        inner.site = o.site;
        inner.focus_flag |= o.focus_flag;
        inner.autofocus |= o.autofocus;
        inner.click_through |= o.click_through;
        inner.own_keys |= o.own_keys;
        inner.painter = o.painter.or(inner.painter);
        inner.focus_name = o.focus_name.or(inner.focus_name);
        inner.remote.extend(o.remote);
        inner.hotkeys.extend(o.hotkeys);
        inner.tooltip = o.tooltip.or(inner.tooltip);
        inner.effect_click |= o.effect_click;
        inner.effect_change = o.effect_change.or(inner.effect_change);
        inner.effect = o.effect.or(inner.effect);
        inner.track_click |= o.track_click;
        inner.scroll_edge = o.scroll_edge.or(inner.scroll_edge);
        inner.disabled |= o.disabled;
        inner.overlays.extend(o.overlays);
        inner.role = o.role.or(inner.role);
        inner.native = o.native.or(inner.native);
        inner.image = o.image.or(inner.image);
        inner.icon = o.icon.or(inner.icon);
        if o.anim.is_some() {
            inner.anim = o.anim;
            inner.anim_name = o.anim_name;
            inner.anim_manual = o.anim_manual;
            inner.anim_once = o.anim_once;
        }
        inner.auto_layout = o.auto_layout.or(inner.auto_layout);
        if o.exit.is_some() {
            inner.exit = o.exit;
            inner.exit_space = o.exit_space;
        }
        inner.virt = o.virt.or(inner.virt);
        let mut provides = o.provides;
        provides.extend(inner.provides);
        inner.provides = provides;
        inner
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

    /// The native view this element stands for, if it is one (see `native_view`).
    pub fn native_content(&self) -> Option<&NativeContent> {
        self.native.as_ref()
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

    /// Make the element (and everything inside it) invisible to the pointer: hover, clicks,
    /// drags, the wheel and tooltips go to whatever is underneath, as if it were not there.
    /// For decoration laid over content (a glow, a gradient fade, a badge, a drag shield).
    ///
    /// Unlike `.disabled(true)` it changes no style and does not stop Tab focus; unlike
    /// `.visibility(..)` it is still drawn. A native web view inside is a separate window
    /// and is not affected.
    pub fn click_through(mut self, on: bool) -> Self {
        self.click_through = on;
        self
    }

    /// Attach a [`Plugin`]: a self-contained view (the node editor, a plot, a map) that paints
    /// the element and handles its input with state of its own, and reports to the app through
    /// callbacks.
    pub fn plug(self, plugin: impl Plugin<M>) -> Self {
        plugin.attach(self)
    }

    /// Paint the element's content yourself. `f` gets the box in window space (logical px) and
    /// appends [`DrawCmd`]s; what it draws is clipped to the box and goes above the element's own
    /// background and below its children. Return `true` to be called again next frame (an
    /// animation in progress), `false` once at rest.
    ///
    /// This is the hook for self-contained views such as the node canvas: the painter and the
    /// pointer/key handlers share state outside the app model, and a handler that changed it
    /// calls `gui_core::request_repaint()` so the retained tree is painted again without
    /// `update` or `view` running.
    pub fn paint_with(mut self, f: impl Fn(Rect, &mut Vec<DrawCmd>) -> bool + 'static) -> Self {
        self.painter = Some(Rc::new(f));
        self
    }

    /// Give the element a name that keyboard shortcuts can address: `Action::focus("search")`,
    /// `Action::press("save")`, `Action::nav("grid", Nav::Down)` (see `App::keys`), and
    /// `set_focus(name)`, which moves keyboard focus here from `update`. Names should be unique in
    /// the view.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.focus_name = Some(name.into());
        self
    }

    /// Style another element by its `name`, driven by this element's state: while `on` holds
    /// here, `f`'s style is laid over the element called `target` (anywhere in the view, a
    /// parent, a sibling, a distant panel). Visual properties only (colors, border, opacity,
    /// shadow, ...): layout does not change. `.transition(..)` on the target eases it.
    ///
    /// ```ignore
    /// div().name("card").transition(140.0)
    ///     .child(icon_button(..).hover_of("card", |s| s.bg(t::accent().with_alpha(0.2))))
    /// ```
    pub fn style_of(
        mut self,
        target: impl Into<String>,
        on: Trigger,
        f: impl FnOnce(StateStyle) -> StateStyle,
    ) -> Self {
        self.remote.push(Remote {
            target: target.into(),
            on,
            style: f(StateStyle::default()).into_inner(),
        });
        self
    }

    /// `style_of(target, Trigger::Hover, f)`: while the pointer is over this element.
    pub fn hover_of(
        self,
        target: impl Into<String>,
        f: impl FnOnce(StateStyle) -> StateStyle,
    ) -> Self {
        self.style_of(target, Trigger::Hover, f)
    }

    /// `style_of(target, Trigger::Active, f)`: while this element is pressed.
    pub fn active_of(
        self,
        target: impl Into<String>,
        f: impl FnOnce(StateStyle) -> StateStyle,
    ) -> Self {
        self.style_of(target, Trigger::Active, f)
    }

    /// `style_of(target, Trigger::Focus, f)`: while this element has keyboard focus.
    pub fn focus_of(
        self,
        target: impl Into<String>,
        f: impl FnOnce(StateStyle) -> StateStyle,
    ) -> Self {
        self.style_of(target, Trigger::Focus, f)
    }

    /// Pressing this key combination (`"ctrl+s"`, `"f2"`, `"/"`) activates the element as if
    /// it was clicked (a focusable element without a click handler takes focus instead),
    /// wherever the keyboard focus is. Plain keys without ctrl/alt are ignored while a text
    /// field has focus. Can be given several times.
    ///
    /// A `spec` that isn't a valid key combination is skipped, with one warning on stderr,
    /// instead of panicking.
    pub fn hotkey(mut self, spec: &str) -> Self {
        match gui_core::Hotkey::parse(spec) {
            Some(hk) => self.hotkeys.push(hk),
            None => crate::keys::warn_bad_hotkey(spec),
        }
        self
    }

    /// A press on this scroll container's scrollbar track beside the thumb pages toward the
    /// pointer (like native scrollbars). Off by default: the thin strip at the edge then stays
    /// clickable for the content under it (list rows, for instance).
    pub fn scrollbar_track_click(mut self, on: bool) -> Self {
        self.track_click = on;
        self
    }

    /// The scroll edge effect for a scroll container: where content has scrolled
    /// under an edge, that edge fades into `color` (use the container's or the bar's background)
    /// over `size` logical px, so content slides softly under bars and headers instead of being
    /// cut off. The fade grows in with the first `size` px of scrolling and is absent when
    /// the content is at rest at that edge.
    pub fn scroll_edge(mut self, color: gui_core::Color, size: f32) -> Self {
        self.scroll_edge = Some((color, size.max(1.0)));
        self
    }

    /// A tooltip: a small label next to the pointer after it has rested on this element for
    /// about half a second; it goes when the pointer leaves, presses or the window loses it.
    /// Works on every element and widget (`button(..).tooltip("Save")`); the innermost hovered
    /// element with a tooltip wins. Disabled elements show theirs too.
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tooltip = Some(Rc::from(text.into()));
        self
    }

    /// Run a shader effect (`gui::fx`) over everything drawn inside this element's box, its own
    /// content included, but not what is painted after it (later siblings, overlays). With a
    /// `duration_ms` it plays once, from when the element first appears. `.effect("ripple")`
    /// or `.effect(Effect::new("ripple").param(0, 0.8))`. A name that is not registered, or a shader
    /// that failed to compile, draws nothing extra.
    ///
    /// An element has **one** effect: calling `effect`, `effect_on_click` or `effect_on_change`
    /// again replaces the earlier one (and its trigger). To run two, put the second on a wrapper
    /// or on a child that fills the box.
    pub fn effect(mut self, effect: impl Into<gui_core::fx::Effect>) -> Self {
        self.effect = Some(effect.into());
        self.effect_click = false;
        self.effect_change = None;
        self
    }

    /// Play a shader effect (`gui::fx`) over this element's box each time it is clicked (mouse
    /// released over it), for the effect's `duration_ms` (300 ms when it has none). Skipped under
    /// Reduce Motion.
    pub fn effect_on_click(mut self, effect: impl Into<gui_core::fx::Effect>) -> Self {
        let e: gui_core::fx::Effect = effect.into();
        self.effect = Some(if e.duration_ms.is_some() {
            e
        } else {
            e.duration_ms(300.0)
        });
        self.effect_click = true;
        self.effect_change = None;
        self
    }

    /// Play a shader effect (`gui::fx`) over this element's box **each time `value` changes**
    /// between two views: `.effect_on_change(self.tab, Effect::new("slot").duration_ms(900.0))`.
    /// Nothing plays when the element first appears (an initial tab does not spin), and the
    /// element keeps its identity, so scroll position, focus and hover inside it survive. The
    /// effect plays for its `duration_ms` (300 ms when it has none) and is skipped under Reduce
    /// Motion. `value` is anything `Hash`: an index, an enum, a string, a tuple.
    pub fn effect_on_change(
        mut self,
        value: impl std::hash::Hash,
        effect: impl Into<gui_core::fx::Effect>,
    ) -> Self {
        use std::hash::Hasher as _;
        let e: gui_core::fx::Effect = effect.into();
        self.effect = Some(if e.duration_ms.is_some() {
            e
        } else {
            e.duration_ms(300.0)
        });
        let mut h = std::collections::hash_map::DefaultHasher::new();
        value.hash(&mut h);
        self.effect_change = Some(h.finish());
        self.effect_click = false;
        self
    }

    /// Lets the element take keyboard focus (by click or Tab) even without key handlers.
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

    /// The pointer entered this element or one of its descendants (like DOM `mouseenter`: it
    /// does not fire again when moving between children). Every element can have it, `div`s
    /// and widgets alike.
    pub fn on_mouse_enter(self, msg: M) -> Self
    where
        M: Clone + 'static,
    {
        self.on_mouse_enter_with(move || msg.clone())
    }

    /// `on_mouse_enter` computing the message.
    pub fn on_mouse_enter_with(mut self, f: impl Fn() -> M + 'static) -> Self {
        self.handlers.mouse_enter = Some(Rc::new(move || Some(f())));
        self
    }

    /// The pointer left this element and all its descendants (like DOM `mouseleave`). Also
    /// fires when the pointer leaves the window.
    pub fn on_mouse_leave(self, msg: M) -> Self
    where
        M: Clone + 'static,
    {
        self.on_mouse_leave_with(move || msg.clone())
    }

    /// `on_mouse_leave` computing the message.
    pub fn on_mouse_leave_with(mut self, f: impl Fn() -> M + 'static) -> Self {
        self.handlers.mouse_leave = Some(Rc::new(move || Some(f())));
        self
    }

    /// Hover state in one handler: `f(true)` when the pointer enters this element (or a
    /// descendant), `f(false)` when it leaves, replacing a pair of `on_mouse_enter` /
    /// `on_mouse_leave`: `.on_hover(move |on| Msg::Hover(i, on))`. It sets both of those handlers.
    pub fn on_hover<F>(mut self, f: F) -> Self
    where
        F: Fn(bool) -> M + 'static,
    {
        let f = Rc::new(f);
        let g = f.clone();
        self.handlers.mouse_enter = Some(Rc::new(move || Some(f(true))));
        self.handlers.mouse_leave = Some(Rc::new(move || Some(g(false))));
        self
    }

    /// The pointer moved while over this element or a descendant (no button needed; use
    /// `on_pointer_drag` for a press-drag). `e.local` is relative to this element. Fires for
    /// the deepest hovered element that has the handler and returns `Some`; `None` lets it
    /// bubble to the next one up.
    pub fn on_mouse_move(mut self, f: impl Fn(&PointerEvent) -> Option<M> + 'static) -> Self {
        self.handlers.mouse_move = Some(Rc::new(f));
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

    /// Emit whatever `f` returns when clicked. `f` may return the message itself (no `Clone`
    /// needed) or an `Option` of it, where `None` sends nothing: run a side effect, or decide at
    /// click time. The modifier keys held at the click are `gui::modifiers()`:
    /// `.on_click_with(|| if gui::modifiers().ctrl { Msg::OpenInNewTab } else { Msg::Open })`.
    pub fn on_click_with<R: Into<Option<M>>>(mut self, f: impl Fn() -> R + 'static) -> Self {
        self.handlers.click = Some(Rc::new(move || f().into()));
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

    /// Middle and right mouse button on this element: `f` gets a [`AuxEvent`] for the press, every
    /// move while it is held (the element has captured the pointer) and the release. The left
    /// button keeps using the `on_pointer_*` handlers. Pressing also focuses the element.
    pub fn on_aux_pointer(mut self, f: impl Fn(&AuxEvent) -> Option<M> + 'static) -> Self {
        self.handlers.aux = Some(Rc::new(f));
        self
    }

    /// Give this element its own keyboard realm: while it (or a descendant) has focus, every
    /// key and character goes to its `on_key_down` / `on_char` handlers and to nothing else.
    /// The app's hotkeys and keymap, Tab focus movement and the default arrow/Enter actions do
    /// not run. For self-contained views (a node editor, a canvas) with hotkeys of their own.
    pub fn own_keys(mut self) -> Self {
        self.own_keys = true;
        self
    }

    /// Wheel that is consumed without producing a message: `f(dx, dy)` returns `true` when it
    /// used the wheel (it stops bubbling and scrolling ancestors). For self-contained views
    /// that keep their own state and call `gui_core::request_repaint()` themselves.
    pub fn on_wheel_capture(mut self, f: impl Fn(f32, f32) -> bool + 'static) -> Self {
        self.handlers.wheel_raw = Some(Rc::new(f));
        self
    }
}

impl<M> Styled for Element<M> {
    fn style_mut(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}
