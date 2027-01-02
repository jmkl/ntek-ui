//! A Blender / Photoshop-style workspace: areas you split, resize, tab, fold and maximize, with an
//! image canvas, a node editor, an inspector and a layer list as the panels.
//!
//! - Drag a border to resize. Drag from the grip in any area's corner: inward splits, outward into
//!   the neighboring area joins (the neighbor is dimmed with an arrow). Areas that can be joined
//!   share a tint. The three-bar button in each header opens the area menu.
//! - Canvas: wheel zooms, middle-drag or dragging empty space pans, click a layer to select it,
//!   then move / scale / rotate it with the gizmo (Shift, Alt, arrows, Esc work as in the
//!   `viewport` example).
//! - Layers: drag a row's grip to reorder; click a row to select it.
//! - "Save layout" keeps `Workspace::snapshot()` text, "Restore layout" brings it back.

use gui::core::Image;
use gui::dock::{AreaId, DockMsg, DockStyle, Workspace, dock};
use gui::nodes::flow::{self, Registry};
use gui::nodes::{Graph, NodeEditor};
use gui::prelude::*;
use gui::viewport::{Event, ImageView, LayerBox, Xform};

const CANVAS: u32 = 0;
const NODES: u32 = 1;
const PROPS: u32 = 2;
const LAYERS: u32 = 3;

const CW: u32 = 640;
const CH: u32 = 400;

const ICON_CANVAS: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'><path d='M2 3h12v10H2z M4 11l3-4 2 3 2-2 1 3z' fill='none' stroke='white' stroke-width='1.3'/></svg>";
const ICON_NODES: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'><path d='M3 3h4v4H3z M9 9h4v4H9z M7 5h3v4' fill='none' stroke='white' stroke-width='1.3'/></svg>";
const ICON_PROPS: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'><path d='M2 4h12 M2 8h12 M2 12h12 M5 2v4 M10 6v4 M6 10v4' fill='none' stroke='white' stroke-width='1.3'/></svg>";
const ICON_LAYERS: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'><path d='M8 2l6 3-6 3-6-3z M2 8l6 3 6-3 M2 11l6 3 6-3' fill='none' stroke='white' stroke-width='1.3'/></svg>";

#[derive(Clone)]
struct Layer {
    id: u64,
    name: &'static str,
    color: [f32; 3],
    xf: Xform,
}

struct Shell {
    ws: Workspace,
    canvas: ImageView<Msg>,
    layers: Vec<Layer>, // bottom first
    selected: Option<u64>,
    undo: Vec<(u64, Xform)>,
    zoom: f32,
    sort: SortState,
    editor: NodeEditor<Msg>,
    saved: Option<String>,
}

#[derive(Clone)]
enum Msg {
    Dock(DockMsg),
    Save,
    Restore,
    Canvas(Event),
    Pick(u64),
    Fit,
    Actual,
    Undo,
    Sort(SortMsg),
    Nodes,
}

/// A tiny CPU compositor for the demo: nearest-neighbor, with rotation.
fn composite(layers: &[Layer], scale: f32) -> Image {
    let (w, h) = (
        ((CW as f32 * scale) as u32).max(1),
        ((CH as f32 * scale) as u32).max(1),
    );
    let mut px = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let p = ((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
            let mut out = [0.0f32; 4];
            for l in layers {
                let (u, v) = l.xf.local(p);
                if u.abs() > l.xf.w / 2.0 || v.abs() > l.xf.h / 2.0 {
                    continue;
                }
                let t = u / l.xf.w + 0.5;
                let shade = if v < -l.xf.h / 2.0 + l.xf.h * 0.12 {
                    0.55
                } else {
                    0.75 + 0.25 * t
                };
                for c in 0..3 {
                    out[c] = l.color[c] * shade;
                }
                out[3] = 1.0;
            }
            let i = ((y * w + x) * 4) as usize;
            for c in 0..4 {
                px[i + c] = (out[c].clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
    }
    Image::from_rgba(w, h, px).expect("size")
}

impl Shell {
    fn boxes(&self) -> Vec<LayerBox> {
        self.layers
            .iter()
            .map(|l| LayerBox::new(l.id, l.xf))
            .collect()
    }

    fn recomposite(&self, scale: f32) {
        let img = composite(&self.layers, scale);
        self.canvas.with(|v| v.set_image(Some(img)));
    }

    fn set_xf(&mut self, id: u64, xf: Xform) {
        if let Some(l) = self.layers.iter_mut().find(|l| l.id == id) {
            l.xf = xf;
        }
    }
}

impl App for Shell {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            // this demo does not use node gizmos: ignore the handle events
            Msg::Canvas(Event::GizmoGrabbed { .. })
            | Msg::Canvas(Event::GizmoDragged { .. })
            | Msg::Canvas(Event::GizmoReleased { .. }) => {}
            Msg::Dock(m) => self.ws.apply(&m),
            Msg::Save => self.saved = Some(self.ws.snapshot()),
            Msg::Restore => {
                if let Some(Ok(w)) = self.saved.as_deref().map(Workspace::restore) {
                    self.ws = w;
                }
            }
            Msg::Canvas(Event::Select(ids)) => self.selected = ids.first().copied(),
            Msg::Canvas(Event::Transforming { changes }) => {
                for (id, xf) in changes {
                    self.set_xf(id, xf);
                }
                self.recomposite(0.5);
            }
            Msg::Canvas(Event::Committed { changes }) => {
                for (id, before, after) in changes {
                    self.set_xf(id, after);
                    self.undo.push((id, before));
                }
                self.recomposite(1.0);
            }
            Msg::Canvas(Event::Zoomed(z)) => self.zoom = z,
            // the viewport owns the keys while focused, so Ctrl+Z/Y never
            // reach the app keymap: route them into our own undo
            Msg::Canvas(Event::Undo) => self.update(Msg::Undo),
            Msg::Canvas(Event::Redo) => {}
            Msg::Pick(id) => {
                self.selected = Some(id);
                self.canvas.with(|v| v.select(Some(id)));
            }
            Msg::Fit => self.canvas.with(|v| v.fit()),
            Msg::Actual => self.canvas.with(|v| v.actual_size()),
            Msg::Undo => {
                if let Some((id, xf)) = self.undo.pop() {
                    self.set_xf(id, xf);
                    let boxes = self.boxes();
                    self.canvas.with(|v| v.set_layers(boxes));
                    self.recomposite(1.0);
                }
            }
            Msg::Sort(m) => {
                if let Some(mv) = self.sort.apply(&m) {
                    // the list shows the top layer first
                    let n = self.layers.len();
                    let layer = self.layers.remove(n - 1 - mv.from);
                    self.layers.insert(n - 1 - mv.to, layer);
                    let boxes = self.boxes();
                    self.canvas.with(|v| v.set_layers(boxes));
                    self.recomposite(1.0);
                }
            }
            Msg::Nodes => {}
        }
        self.zoom = self.canvas.with(|v| v.zoom());
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        let (canvas, editor) = (self.canvas.clone(), self.editor.clone());
        let (layers, selected, sort) = (self.layers.clone(), self.selected, self.sort.clone());
        let zoom = self.zoom;
        let body = move |panel: u32, _area: AreaId| -> Element<Msg> {
            match panel {
                NODES => div().size(full()).plug(editor.clone()),
                PROPS => {
                    let sel = layers.iter().find(|l| Some(l.id) == selected);
                    let info = match sel {
                        Some(l) => vec![
                            format!("Layer: {}", l.name),
                            format!(
                                "x {:.1}   y {:.1}",
                                l.xf.cx - l.xf.w / 2.0,
                                l.xf.cy - l.xf.h / 2.0
                            ),
                            format!("w {:.1}   h {:.1}", l.xf.w, l.xf.h),
                            format!("rotation {:.1}\u{b0}", l.xf.rot.to_degrees()),
                        ],
                        None => vec!["No layer selected".into()],
                    };
                    div()
                        .p(3.0)
                        .gap(2.0)
                        .flex_col()
                        .child(text("Inspector").text_size(14.0))
                        .children(info.into_iter().map(|s| text(s)))
                        .child(text(format!("zoom {:.0} %", zoom * 100.0)).text_color(t_muted()))
                }
                LAYERS => {
                    let n = layers.len();
                    let row = move |l: &Layer, on: bool| {
                        let c = div()
                            .px(2.0)
                            .py(1.0)
                            .rounded(1.0)
                            .on_click(Msg::Pick(l.id))
                            .child(text(l.name));
                        if on { c.bg(rgb(0x2b3a55)) } else { c }
                    };
                    let shown: Vec<Layer> = layers.iter().rev().cloned().collect();
                    let ghost = shown.clone();
                    div().p(3.0).child(
                        sortable(&sort, Msg::Sort)
                            .items(shown.iter().map(|l| row(l, Some(l.id) == selected)))
                            .ghost(move |i| row(&ghost[i.min(n - 1)], false)),
                    )
                }
                _ => div().size(full()).plug(canvas.clone()),
            }
        };
        div()
            .size(full())
            .flex_col()
            .child(
                div()
                    .flex_row()
                    .items_center()
                    .gap(2.0)
                    .p(1.5)
                    .child(button("Save layout", Msg::Save))
                    .child(button("Restore layout", Msg::Restore))
                    .child(button("Undo transform", Msg::Undo))
                    .child(text(match &self.saved {
                        Some(s) => format!("saved: {}", s.chars().take(60).collect::<String>()),
                        None => "no saved layout".into(),
                    })),
            )
            .child(
                div().w(full()).flex_1().child(
                    dock(&self.ws, Msg::Dock)
                        .panel(CANVAS, "Canvas")
                        .panel(NODES, "Node Editor")
                        .panel(PROPS, "Inspector")
                        .panel(LAYERS, "Layers")
                        .icon(CANVAS, gui::icon_svg(ICON_CANVAS))
                        .icon(NODES, gui::icon_svg(ICON_NODES))
                        .icon(PROPS, gui::icon_svg(ICON_PROPS))
                        .icon(LAYERS, gui::icon_svg(ICON_LAYERS))
                        // tools at the right end of the Canvas header
                        .header_end(|panel, _| {
                            if panel == CANVAS {
                                div()
                                    .flex_row()
                                    .gap(1.0)
                                    .child(
                                        button("Fit", Msg::Fit)
                                            .sized(Size::Xs)
                                            .variant(Variant::Ghost),
                                    )
                                    .child(
                                        button("1:1", Msg::Actual)
                                            .sized(Size::Xs)
                                            .variant(Variant::Ghost),
                                    )
                            } else {
                                div()
                            }
                        })
                        .style(DockStyle::default())
                        .body(body),
                ),
            )
    }
}

fn t_muted() -> Color {
    gui::widgets::theme::muted()
}

fn main() {
    let reg = Registry::with_std();
    let editor = NodeEditor::new(Graph::new())
        .catalog(reg.catalog())
        .on_event(|_| Some(Msg::Nodes));
    editor.with(|c| c.set_compat(flow::compat));

    let layers = vec![
        Layer {
            id: 1,
            name: "Background",
            color: [0.25, 0.45, 0.8],
            xf: Xform::from_rect(0.0, 0.0, CW as f32, CH as f32),
        },
        Layer {
            id: 2,
            name: "Title",
            color: [0.95, 0.8, 0.2],
            xf: Xform::from_rect(120.0, 140.0, 400.0, 110.0),
        },
        Layer {
            id: 3,
            name: "Badge",
            color: [0.9, 0.3, 0.3],
            xf: Xform {
                cx: 480.0,
                cy: 110.0,
                w: 130.0,
                h: 130.0,
                rot: 0.4,
            },
        },
    ];
    let canvas = ImageView::new(CW as f32, CH as f32).on_event(|e| Some(Msg::Canvas(e.clone())));

    // canvas on the left, inspector and layers stacked on the right, node editor underneath
    let mut ws = Workspace::new(CANVAS);
    let root = ws.areas()[0].id;
    let right = ws.split(root, gui::dock::Axis::Row, 0.72, PROPS);
    let nodes = ws.split(root, gui::dock::Axis::Column, 0.65, NODES);
    let _ = nodes;
    if let Some(r) = right {
        ws.split(r, gui::dock::Axis::Column, 0.4, LAYERS);
    }

    let demo = Shell {
        ws,
        canvas,
        layers,
        selected: None,
        undo: Vec::new(),
        zoom: 1.0,
        sort: SortState::new(),
        editor,
        saved: None,
    };
    let boxes = demo.boxes();
    demo.canvas.with(|v| v.set_layers(boxes));
    demo.recomposite(1.0);
    run("dock", (1280, 800), demo).expect("window");
}
