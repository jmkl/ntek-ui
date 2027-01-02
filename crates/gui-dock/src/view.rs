//! Drawing a [`Workspace`] with the app's widgets as area bodies, and turning the user's
//! actions into [`DockMsg`]s.

use std::rc::Rc;

use gui_core::{Color, CursorIcon, DrawCmd, Icon, Point};
use gui_style::{Styled, full, px};
use gui_ui::{Element, Overlay, Placement, div, icon, text};
use gui_widgets::theme as t;
use gui_widgets::{menu, menu_item};

use crate::model::{
    Area, AreaId, Axis, Corner, CornerDrag, Intent, Node, Painted, PanelId, Rect, Split, Workspace,
};

/// Colors that tell which areas can be joined: both halves of a pair share one.
const PAIR_COLORS: [u32; 6] = [0x3b82f6, 0xf59e0b, 0x10b981, 0xec4899, 0x8b5cf6, 0x06b6d4];

/// Corner radius of an area: the container's rounding/clip and the outline
/// drawn on top of the body must use this same value to line up.
const AREA_RADIUS: f32 = 2.0;

/// The colors and switches of the dock's chrome. Every color is optional: `None` follows the
/// current theme (and changes with it). Set what you want to override:
///
/// ```ignore
/// dock(&ws, Msg::Dock).style(DockStyle {
///     header: Some(rgb(0x1b1f27)),
///     focus: Some(rgb(0xf59e0b)),
///     tint_pairs: false,                       // no colors for joinable areas
///     ..DockStyle::default()
/// })
/// ```
#[derive(Clone, Debug)]
pub struct DockStyle {
    /// header strip background
    pub header: Option<Color>,
    /// area body background (also the active tab's)
    pub body: Option<Color>,
    /// area outline and the borders between areas
    pub border: Option<Color>,
    /// outline of the focused area, and the split/join previews
    pub focus: Option<Color>,
    /// the active tab's title and icon
    pub text: Option<Color>,
    /// inactive tabs, the menu button, the corner grips
    pub muted: Option<Color>,
    /// tint the two halves of every joinable pair alike (default on)
    pub tint_pairs: bool,
    /// the tints, used in turn for the pairs (default: blue, amber, green, pink, violet, cyan)
    pub pair_colors: Vec<Color>,
    /// how strongly a pair's color shows in the headers, 0..1 (default 0.28)
    pub header_tint: f32,
    /// how strongly it shows in the bodies, 0..1 (default 0.06)
    pub body_tint: f32,
}

impl Default for DockStyle {
    fn default() -> DockStyle {
        DockStyle {
            header: None,
            body: None,
            border: None,
            focus: None,
            text: None,
            muted: None,
            tint_pairs: true,
            pair_colors: PAIR_COLORS.iter().map(|c| Color::hex(*c)).collect(),
            header_tint: 0.28,
            body_tint: 0.06,
        }
    }
}

/// Side of the square action zone in each corner of an area, px.
const CORNER: f32 = 12.0;

/// What the user did to the layout. Feed it to [`Workspace::apply`] in `update`.
#[derive(Clone, Debug, PartialEq)]
pub enum DockMsg {
    /// a border was dragged: the split's new ratio
    Ratio {
        /// the split
        split: u32,
        /// the first side's share
        ratio: f32,
    },
    /// the pointer entered an area: it has the keyboard
    Focus(AreaId),
    /// a tab was clicked
    Tab {
        /// the area
        area: AreaId,
        /// the tab
        index: usize,
    },
    /// a tab's close button was clicked
    CloseTab {
        /// the area
        area: AreaId,
        /// the tab
        index: usize,
    },
    /// "split" in the area menu: the new area shows the same panel
    Split {
        /// the area
        area: AreaId,
        /// how
        axis: Axis,
    },
    /// "close area" in the area menu
    CloseArea(AreaId),
    /// fold or unfold an area
    Collapse(AreaId),
    /// maximize or restore an area
    Maximize(AreaId),
    /// open the area's menu (or close it: `None`)
    Menu(Option<AreaId>),
    /// show another panel in an area, replacing the one shown
    SetPanel {
        /// the area
        area: AreaId,
        /// the panel
        panel: PanelId,
    },
    /// open another panel in a new tab
    NewTab {
        /// the area
        area: AreaId,
        /// the panel
        panel: PanelId,
    },
    /// the pointer went down on an area's corner (window space)
    CornerDown {
        /// the area
        area: AreaId,
        /// which corner
        corner: Corner,
        /// where
        pos: (f32, f32),
    },
    /// the pointer moved during a corner drag (window space)
    CornerDrag((f32, f32)),
    /// the pointer was released: split or join, if the drag means one
    CornerUp,
    /// the drag was interrupted: change nothing
    CornerCancel,
}

impl Workspace {
    /// Carry out what the user did.
    pub fn apply(&mut self, m: &DockMsg) {
        if !matches!(m, DockMsg::Menu(_)) {
            self.menu = None;
        }
        match *m {
            DockMsg::Ratio { split, ratio } => self.set_ratio(split, ratio),
            DockMsg::Focus(a) => self.set_focus(a),
            DockMsg::Tab { area, index } => self.set_active(area, index),
            DockMsg::CloseTab { area, index } => {
                self.close_tab(area, index);
            }
            DockMsg::Split { area, axis } => {
                if let Some(p) = self.area(area).map(Area::panel) {
                    self.split(area, axis, 0.5, p);
                }
            }
            DockMsg::CloseArea(a) => {
                self.close_area(a);
            }
            DockMsg::Collapse(a) => self.toggle_collapse(a),
            DockMsg::Maximize(a) => self.toggle_maximize(a),
            DockMsg::Menu(a) => self.menu = a,
            DockMsg::SetPanel { area, panel } => self.set_panel(area, panel),
            DockMsg::NewTab { area, panel } => self.add_tab(area, panel),
            DockMsg::CornerDown { area, corner, pos } => self.begin_corner(area, corner, pos),
            DockMsg::CornerDrag(pos) => self.drag_corner(pos),
            DockMsg::CornerUp => {
                self.end_corner(true);
            }
            DockMsg::CornerCancel => {
                self.end_corner(false);
            }
        }
    }
}

type Body<M> = Rc<dyn Fn(PanelId, AreaId) -> Element<M>>;

/// The view of a workspace: set the panels' names with [`Dock::panel`] and their contents with
/// [`Dock::body`], then turn it into an element.
pub struct Dock<M> {
    root: Node,
    maximized: Option<AreaId>,
    menu: Option<AreaId>,
    focus: AreaId,
    painted: Painted,
    corner: Option<CornerDrag>,
    intent: Intent,
    pairs: Vec<(AreaId, AreaId)>,
    style: DockStyle,
    icons: Vec<(PanelId, Icon)>,
    header_end: Option<Rc<dyn Fn(PanelId, AreaId) -> Element<M>>>,
    wrap: Rc<dyn Fn(DockMsg) -> M>,
    panels: Vec<(PanelId, String)>,
    body: Option<Body<M>>,
    header_h: f32,
}

/// Draw `ws`; `wrap` turns a [`DockMsg`] into the app's message.
pub fn dock<M: Clone + 'static>(ws: &Workspace, wrap: impl Fn(DockMsg) -> M + 'static) -> Dock<M> {
    Dock {
        root: ws.root.clone(),
        maximized: ws.maximized,
        menu: ws.menu,
        focus: ws.focus(),
        painted: ws.painted.clone(),
        corner: ws.corner_drag().copied(),
        intent: ws.corner_intent(),
        pairs: ws.sibling_pairs(),
        style: DockStyle::default(),
        icons: Vec::new(),
        header_end: None,
        wrap: Rc::new(wrap),
        panels: Vec::new(),
        body: None,
        header_h: ws.header_h(),
    }
}

impl<M: Clone + 'static> Dock<M> {
    /// Name a panel (shown on its tab and in the menus). Panels that are not named here cannot
    /// be picked from the menus.
    pub fn panel(mut self, id: PanelId, title: impl Into<String>) -> Self {
        self.panels.push((id, title.into()));
        self
    }

    /// What an area shows for a panel: called with the panel and the area it is in. Widgets
    /// in the body are ordinary: their messages are the app's own.
    pub fn body(mut self, f: impl Fn(PanelId, AreaId) -> Element<M> + 'static) -> Self {
        self.body = Some(Rc::new(f));
        self
    }

    /// The color shared by an area and the one it can be joined with; `None` for an area that
    /// has no such partner (its sibling is split further).
    fn pair_color(&self, id: AreaId) -> Option<Color> {
        if !self.style.tint_pairs || self.style.pair_colors.is_empty() {
            return None;
        }
        let i = self.pairs.iter().position(|&(a, b)| a == id || b == id)?;
        Some(self.style.pair_colors[i % self.style.pair_colors.len()])
    }

    /// Colors and switches of the chrome (see [`DockStyle`]).
    pub fn style(mut self, style: DockStyle) -> Self {
        self.style = style;
        self
    }

    /// Override the area header height in logical pixels (default `HEADER_H`).
    pub fn header_height(mut self, h: f32) -> Self {
        self.header_h = h.max(16.0);
        self
    }

    /// An icon in front of a panel's tab title. It takes the tab's text color (and so follows
    /// [`DockStyle::text`] and [`DockStyle::muted`]); a multi-color SVG is drawn as a mask.
    pub fn icon(mut self, id: PanelId, icon: Icon) -> Self {
        self.icons.push((id, icon));
        self
    }

    /// Something of your own at the right end of every area's header, before the menu button
    /// (a tool, a search box, a view-mode toggle). Called with the panel the area shows and
    /// the area, so it can differ per panel.
    pub fn header_end(mut self, f: impl Fn(PanelId, AreaId) -> Element<M> + 'static) -> Self {
        self.header_end = Some(Rc::new(f));
        self
    }

    fn c_header(&self) -> Color {
        self.style.header.unwrap_or_else(t::surface_lo)
    }
    fn c_body(&self) -> Color {
        self.style.body.unwrap_or_else(t::surface)
    }
    fn c_border(&self) -> Color {
        self.style.border.unwrap_or_else(t::border)
    }
    fn c_focus(&self) -> Color {
        self.style.focus.unwrap_or_else(t::accent)
    }
    fn c_text(&self) -> Color {
        self.style.text.unwrap_or_else(t::text)
    }
    fn c_muted(&self) -> Color {
        self.style.muted.unwrap_or_else(t::muted)
    }

    fn title(&self, p: PanelId) -> String {
        self.panels
            .iter()
            .find(|(i, _)| *i == p)
            .map_or_else(|| format!("Panel {p}"), |(_, t)| t.clone())
    }

    fn msg(&self, m: DockMsg) -> M {
        (self.wrap)(m)
    }

    fn node(&self, n: &Node) -> Element<M> {
        match n {
            Node::Area(a) => self.area(a),
            Node::Split(s) => self.split(s),
        }
    }

    fn split(&self, s: &Split) -> Element<M> {
        let row = s.axis == Axis::Row;
        let folded = |n: &Node| matches!(n, Node::Area(a) if a.collapsed);
        let side = |n: &Node, share: f32, other_folded: bool| {
            let e = self.node(n);
            if folded(n) {
                // a folded area keeps only its header
                e.h(px(self.header_h)).grow(0.0).shrink(false)
            } else if other_folded {
                e.grow(1.0).shrink(true).basis(px(0.0))
            } else {
                e.grow(share).shrink(true).basis(px(0.0))
            }
            .min_w(px(48.0))
            .min_h(px(self.header_h))
        };
        let (a, b) = (
            side(&s.a, s.ratio, folded(&s.b)),
            side(&s.b, 1.0 - s.ratio, folded(&s.a)),
        );
        let (id, painted) = (s.id, self.painted.clone());
        let handle = {
            let (painted, wrap) = (self.painted.clone(), self.wrap.clone());
            let h = div()
                .bg(Color::TRANSPARENT)
                .cursor(if row {
                    CursorIcon::ResizeH
                } else {
                    CursorIcon::ResizeV
                })
                .hover(|s| s.bg(self.c_focus().with_alpha(0.45)))
                .on_pointer_down(|_| None)
                .on_pointer_drag(move |p| {
                    let (x, y, w, h) = *painted.splits.borrow().get(&id)?;
                    let (origin, len, at) = if row {
                        (x, w, p.pos.x)
                    } else {
                        (y, h, p.pos.y)
                    };
                    let gap = 4.0f32;
                    let free = (len - gap).max(1.0);
                    let ratio = (at - origin - gap * 0.5) / free;
                    Some(wrap(DockMsg::Ratio { split: id, ratio }))
                });
            if row {
                h.w(px(4.0)).h(full())
            } else {
                h.h(px(4.0)).w(full())
            }
        };
        let c = div().w(full()).h(full()).overflow_hidden();
        let c = if row { c.flex_row() } else { c.flex_col() };
        c.paint_with(move |r, _| {
            painted.splits.borrow_mut().insert(id, (r.x, r.y, r.w, r.h));
            false
        })
        .child(a)
        .child(handle)
        .child(b)
    }

    fn area(&self, a: &Area) -> Element<M> {
        let id = a.id;
        let focused = self.focus == id;
        let header = self.header(a);
        let painted = self.painted.clone();
        let mut e = div()
            .flex_col()
            .rounded(AREA_RADIUS)
            .overflow_hidden()
            .bg(match self.pair_color(id) {
                Some(c) => self.c_body().lerp(c, self.style.body_tint),
                None => self.c_body(),
            })
            .on_mouse_enter(self.msg(DockMsg::Focus(id)))
            .paint_with(move |r, _| {
                painted.areas.borrow_mut().insert(
                    id.0,
                    Rect {
                        x: r.x,
                        y: r.y,
                        w: r.w,
                        h: r.h,
                    },
                );
                false
            })
            .child(header);
        if !a.collapsed {
            let body = match &self.body {
                Some(f) => f(a.panel(), id),
                None => text(self.title(a.panel())).text_color(self.c_muted()),
            };
            e = e
                .child(div().w(full()).h(px(1.0)).bg(self.c_border()))
                .child(div().flex_1().overflow_hidden().child(body));
        }
        // always present (an empty one when idle) so the children keep their places while a
        // corner drag is captured
        e = e.child(self.preview(id));
        // The outline is drawn here, on top of the body, rather than as
        // the container's own border: a container border paints before
        // its children, so a full-bleed body (canvas, node graph) would
        // cover it. This rect is the area's outer rect and uses the same
        // 2.0 radius as the container's rounding/clip, so the outline
        // follows the dock content's corners exactly. (Under the corner
        // hotspots, so their hit areas stay topmost.)
        let outline = if focused {
            self.c_focus()
        } else {
            self.c_border()
        };
        // click-through: this paint-only overlay covers the whole area, so
        // without it the topmost element would swallow every click below
        // it (header menu button, canvas/graph input, ...).
        e = e.child(
            div()
                .absolute()
                .inset(0.0)
                .click_through(true)
                .paint_with(move |r, out| {
                    out.push(DrawCmd::Rect {
                        rect: r,
                        color: Color::TRANSPARENT,
                        radius: gui_core::Corners::all(AREA_RADIUS),
                        border_width: 1.0,
                        border_color: outline,
                    });
                    false
                }),
        );
        if self.maximized.is_none() {
            for c in Corner::ALL {
                e = e.child(self.hotspot(id, c));
            }
        }
        e
    }

    /// The action zone of one corner.
    fn hotspot(&self, area: AreaId, corner: Corner) -> Element<M> {
        let (w1, w2, w3, w4) = (
            self.wrap.clone(),
            self.wrap.clone(),
            self.wrap.clone(),
            self.wrap.clone(),
        );
        let grip = self.c_muted().with_alpha(0.75);
        let e = div()
            .absolute()
            .w(px(CORNER))
            .h(px(CORNER))
            .opacity(0.0)
            .hover(|s| s.opacity(1.0))
            .cursor(CursorIcon::Pointer);
        let e = match corner {
            Corner::TopLeft => e.top(0.0).left(0.0),
            Corner::TopRight => e.top(0.0).right(0.0),
            Corner::BottomRight => e.bottom(0.0).right(0.0),
            Corner::BottomLeft => e.bottom(0.0).left(0.0),
        };
        e.paint_with(move |r, out| {
            // two short diagonal strokes, the grip Blender draws in every corner
            let (cx, ix) = if matches!(corner, Corner::TopLeft | Corner::BottomLeft) {
                (r.x + 1.0, 1.0)
            } else {
                (r.x + r.w - 1.0, -1.0)
            };
            let (cy, iy) = if matches!(corner, Corner::TopLeft | Corner::TopRight) {
                (r.y + 1.0, 1.0)
            } else {
                (r.y + r.h - 1.0, -1.0)
            };
            for k in [8.0f32, 5.0] {
                out.push(DrawCmd::Line {
                    from: Point {
                        x: cx + ix * 1.0,
                        y: cy + iy * k,
                    },
                    to: Point {
                        x: cx + ix * k,
                        y: cy + iy * 1.0,
                    },
                    width: 1.0,
                    color: grip,
                });
            }
            false
        })
        .on_pointer_down(move |p| {
            Some(w1(DockMsg::CornerDown {
                area,
                corner,
                pos: (p.pos.x, p.pos.y),
            }))
        })
        .on_pointer_drag(move |p| Some(w2(DockMsg::CornerDrag((p.pos.x, p.pos.y)))))
        .on_pointer_up(move |_| Some(w3(DockMsg::CornerUp)))
        .on_pointer_cancel(move || Some(w4(DockMsg::CornerCancel)))
    }

    /// What the corner drag will do, drawn over the areas it touches: the cut line and the new
    /// half for a split; for a join the area that goes is dimmed and an arrow points into it.
    fn preview(&self, area: AreaId) -> Element<M> {
        let idle = || div().absolute().w(px(0.0)).h(px(0.0));
        if self.corner.is_none() {
            return idle();
        }
        let accent = self.c_focus();
        match self.intent {
            Intent::Split {
                area: a,
                axis,
                ratio,
                new_first,
            } if a == area => div().absolute().inset(0.0).paint_with(move |r, out| {
                let rect = |x: f32, y: f32, w: f32, h: f32, c: Color| DrawCmd::Rect {
                    rect: gui_core::Rect { x, y, w, h },
                    color: c,
                    radius: gui_core::Corners::ZERO,
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                };
                let tint = accent.with_alpha(0.16);
                let line = accent.with_alpha(0.95);
                match axis {
                    Axis::Row => {
                        let x = r.x + r.w * ratio;
                        let (nx, nw) = if new_first {
                            (r.x, x - r.x)
                        } else {
                            (x, r.x + r.w - x)
                        };
                        out.push(rect(nx, r.y, nw, r.h, tint));
                        out.push(rect(x - 1.0, r.y, 2.0, r.h, line));
                    }
                    Axis::Column => {
                        let y = r.y + r.h * ratio;
                        let (ny, nh) = if new_first {
                            (r.y, y - r.y)
                        } else {
                            (y, r.y + r.h - y)
                        };
                        out.push(rect(r.x, ny, r.w, nh, tint));
                        out.push(rect(r.x, y - 1.0, r.w, 2.0, line));
                    }
                }
                false
            }),
            Intent::Join { keep, remove } if remove == area => {
                let painted = self.painted.clone();
                div().absolute().inset(0.0).paint_with(move |r, out| {
                    out.push(DrawCmd::Rect {
                        rect: r,
                        color: Color::BLACK.with_alpha(0.5),
                        radius: gui_core::Corners::ZERO,
                        border_width: 2.0,
                        border_color: accent,
                    });
                    // an arrow from the area that grows, through this one
                    let from = painted.areas.borrow().get(&keep.0).copied();
                    if let Some(k) = from {
                        let (kx, ky) = (k.x + k.w / 2.0, k.y + k.h / 2.0);
                        let (rx, ry) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                        let (dx, dy) = (rx - kx, ry - ky);
                        let (ux, uy) = if dx.abs() >= dy.abs() {
                            (dx.signum(), 0.0)
                        } else {
                            (0.0, dy.signum())
                        };
                        let len = 22.0;
                        let (tx, ty) = (rx + ux * len, ry + uy * len);
                        let (bx, by) = (rx - ux * len, ry - uy * len);
                        let col = accent;
                        out.push(DrawCmd::Line {
                            from: Point { x: bx, y: by },
                            to: Point { x: tx, y: ty },
                            width: 3.0,
                            color: col,
                        });
                        // the head: two strokes back from the tip
                        for s in [-1.0f32, 1.0] {
                            out.push(DrawCmd::Line {
                                from: Point { x: tx, y: ty },
                                to: Point {
                                    x: tx - ux * 10.0 - uy * 10.0 * s,
                                    y: ty - uy * 10.0 + ux * 10.0 * s,
                                },
                                width: 3.0,
                                color: col,
                            });
                        }
                    }
                    false
                })
            }
            _ => idle(),
        }
    }

    fn header(&self, a: &Area) -> Element<M> {
        let id = a.id;
        let active_panel = a.panel();
        let (c_text, c_muted) = (self.c_text(), self.c_muted());
        let active_icon = self
            .icons
            .iter()
            .find(|(p, _)| *p == active_panel)
            .map(|(_, ic)| ic.clone());

        let mut left = div().flex_row().items_center().gap(1.5).h(full());
        if let Some(ic) = &active_icon {
            left = left.child(icon(ic.clone()).size(3.5).tint(c_text));
        }
        left = left.child(
            text(self.title(active_panel))
                .text_size(12.0)
                .text_color(c_text)
                .nowrap(),
        );

        let open = self.menu == Some(id);
        let mut selector = div()
            .h(px((self.header_h - 6.0).max(16.0)))
            .px(1.5)
            .rounded(1.0)
            .flex_row()
            .items_center()
            .gap(1.0)
            .hover(|s| s.bg(t::surface_hi()))
            .on_click(self.msg(DockMsg::Menu(if open { None } else { Some(id) })));
        if let Some(ic) = active_icon {
            selector = selector.child(icon(ic).size(3.25).tint(c_muted));
        }
        selector = selector
            .child(text("▾").text_size(10.5).text_color(c_muted))
            .overlay_if(open, || {
                Overlay::new(menu(self.menu_items(a)).width(48.0), Placement::BelowEnd)
                    .on_dismiss(self.msg(DockMsg::Menu(None)))
            });

        div()
            .h(px(self.header_h))
            .shrink(false)
            // room for the corner action zones at both ends
            .px(3.0)
            .flex_row()
            .items_center()
            .justify_between()
            .child(left)
            .child({
                let mut end = div().flex_row().items_center().gap(1.0).h(full());
                if let Some(f) = &self.header_end {
                    end = end.child(f(active_panel, id));
                }
                end.child(selector)
            })
    }

    fn menu_items(&self, a: &Area) -> Vec<Element<M>> {
        let id = a.id;
        let mut v: Vec<Element<M>> = Vec::new();
        let mut item = |label: String, m: DockMsg| v.push(menu_item(label, self.msg(m)).into());
        for (p, title) in &self.panels {
            let prefix = if *p == a.panel() { "✓ " } else { "   " };
            item(
                format!("{prefix}{title}"),
                DockMsg::SetPanel {
                    area: id,
                    panel: *p,
                },
            );
        }
        item(
            "Split Right".into(),
            DockMsg::Split {
                area: id,
                axis: Axis::Row,
            },
        );
        item(
            "Split Down".into(),
            DockMsg::Split {
                area: id,
                axis: Axis::Column,
            },
        );
        item(
            if a.collapsed { "Expand" } else { "Collapse" }.into(),
            DockMsg::Collapse(id),
        );
        item(
            if self.maximized == Some(id) {
                "Restore"
            } else {
                "Maximize"
            }
            .into(),
            DockMsg::Maximize(id),
        );
        if self.root_has_many() {
            item("Close Area".into(), DockMsg::CloseArea(id));
        }
        v
    }

    fn root_has_many(&self) -> bool {
        matches!(self.root, Node::Split(_))
    }

    fn find(&self, id: AreaId) -> Option<Area> {
        fn go(n: &Node, id: AreaId) -> Option<Area> {
            match n {
                Node::Area(a) if a.id == id => Some(a.clone()),
                Node::Area(_) => None,
                Node::Split(s) => go(&s.a, id).or_else(|| go(&s.b, id)),
            }
        }
        go(&self.root, id)
    }

    fn build(self) -> Element<M> {
        let gutter = self
            .style
            .header
            .unwrap_or_else(t::surface_deep)
            .lerp(Color::BLACK, 0.45);
        let root = match self.maximized.and_then(|m| self.find(m)) {
            Some(a) => self.area(&a),
            None => self.node(&self.root),
        };
        div()
            .w(full())
            .h(full())
            .p(1.0)
            .bg(gutter)
            .child(root.w(full()).h(full()))
    }
}

impl<M: Clone + 'static> From<Dock<M>> for Element<M> {
    fn from(d: Dock<M>) -> Element<M> {
        d.build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_edit_the_layout_and_close_the_menu() {
        let mut w = Workspace::new(0);
        let a = w.areas()[0].id;
        w.apply(&DockMsg::Menu(Some(a)));
        assert_eq!(w.menu, Some(a));
        w.apply(&DockMsg::Split {
            area: a,
            axis: Axis::Row,
        });
        assert_eq!(w.menu, None);
        assert_eq!(w.areas().len(), 2);
        // the new area shows what the old one did
        assert!(w.areas().iter().all(|x| x.panel() == 0));
        let b = w.areas()[1].id;
        w.apply(&DockMsg::NewTab { area: b, panel: 5 });
        w.apply(&DockMsg::CloseTab { area: b, index: 0 });
        assert_eq!(w.area(b).unwrap().tabs, vec![5]);
        w.apply(&DockMsg::CloseArea(b));
        assert_eq!(w.areas().len(), 1);
    }

    #[test]
    fn a_drag_ratio_message_moves_the_border() {
        let mut w = Workspace::new(0);
        let a = w.areas()[0].id;
        w.split(a, Axis::Column, 0.5, 1);
        let Node::Split(s) = w.root() else { panic!() };
        let id = s.id;
        w.apply(&DockMsg::Ratio {
            split: id,
            ratio: 0.25,
        });
        let Node::Split(s) = w.root() else { panic!() };
        assert_eq!(s.ratio, 0.25);
    }

    #[test]
    fn the_view_builds_for_every_state() {
        let mut w = Workspace::new(0);
        let a = w.areas()[0].id;
        let b = w.split(a, Axis::Row, 0.5, 1).unwrap();
        w.toggle_collapse(b);
        w.apply(&DockMsg::Menu(Some(a)));
        let _: Element<u8> = dock(&w, |_| 0u8).panel(0, "A").panel(1, "B").into();
        w.toggle_maximize(a);
        let _: Element<u8> = dock(&w, |_| 0u8).into();
    }

    #[test]
    fn style_icons_and_the_header_slot_build() {
        let mut w = Workspace::new(0);
        let a = w.areas()[0].id;
        w.split(a, Axis::Row, 0.5, 1);
        w.add_tab(a, 1);
        let svg = gui_core::icon_svg(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 8 8'><rect width='8' height='8'/></svg>",
        );
        let _: Element<u8> = dock(&w, |_| 0u8)
            .panel(0, "A")
            .panel(1, "B")
            .icon(0, svg)
            .header_end(|panel, _| text(format!("tool {panel}")))
            .style(DockStyle {
                header: Some(Color::hex(0x101820)),
                tint_pairs: false,
                pair_colors: Vec::new(),
                ..DockStyle::default()
            })
            .into();
    }

    #[test]
    fn pair_colors_follow_the_style() {
        let mut w = Workspace::new(0);
        let a = w.areas()[0].id;
        let b = w.split(a, Axis::Row, 0.5, 1).unwrap();
        let d: Dock<u8> = dock(&w, |_| 0u8);
        let on = d.pair_color(a);
        assert!(
            on.is_some() && on == d.pair_color(b),
            "a pair shares its tint"
        );
        let off = dock(&w, |_| 0u8).style(DockStyle {
            tint_pairs: false,
            ..DockStyle::default()
        });
        assert_eq!(off.pair_color(a), None);
        let one = dock(&w, |_| 0u8).style(DockStyle {
            pair_colors: vec![Color::hex(0xff0000)],
            ..DockStyle::default()
        });
        assert_eq!(one.pair_color(a), Some(Color::hex(0xff0000)));
    }
}
