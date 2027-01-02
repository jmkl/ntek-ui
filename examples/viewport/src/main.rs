//! A Photoshop-style canvas: zoom with the wheel, pan with the middle button or by dragging empty
//! space, click a layer to select it, then move, scale and rotate it with the gizmo.
//!
//! The viewport only draws the image it is given and the gizmo over it. This example plays the
//! host: a tiny CPU compositor (nearest-neighbor, with rotation) that runs at half size while a
//! drag is live and at full size when it ends. Undo steps come from `Committed` only.

use gui::core::Image;
use gui::prelude::*;
use gui::viewport::{Event, ImageView, LayerBox, Xform};

const CW: u32 = 640;
const CH: u32 = 400;

#[derive(Clone)]
struct Layer {
    id: u64,
    name: &'static str,
    color: [f32; 3],
    xf: Xform,
}

struct Demo {
    view: ImageView<Msg>,
    layers: Vec<Layer>,
    selected: Option<u64>,
    undo: Vec<(u64, Xform)>,
    zoom: f32,
}

#[derive(Clone)]
enum Msg {
    Canvas(Event),
    Pick(u64),
    Fit,
    Actual,
    In,
    Out,
    Undo,
    KeepRatio(bool),
}

/// Composite `layers` (bottom first) at `scale` of the canvas size.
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
                // a gradient along the layer's own x axis and a dark top stripe show the rotation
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

impl Demo {
    fn boxes(&self) -> Vec<LayerBox> {
        self.layers
            .iter()
            .map(|l| LayerBox::new(l.id, l.xf))
            .collect()
    }

    fn recomposite(&self, scale: f32) {
        let img = composite(&self.layers, scale);
        self.view.with(|v| v.set_image(Some(img)));
    }

    fn set_xf(&mut self, id: u64, xf: Xform) {
        if let Some(l) = self.layers.iter_mut().find(|l| l.id == id) {
            l.xf = xf;
        }
    }
}

impl App for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            // this demo does not use node gizmos: ignore the handle events
            Msg::Canvas(Event::GizmoGrabbed { .. })
            | Msg::Canvas(Event::GizmoDragged { .. })
            | Msg::Canvas(Event::GizmoReleased { .. }) => {}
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
                self.view.with(|v| v.select(Some(id)));
            }
            Msg::Fit => self.view.with(|v| v.fit()),
            Msg::Actual => {
                self.view.with(|v| v.actual_size());
                self.zoom = 1.0;
            }
            Msg::In => self.view.with(|v| v.zoom_by(1.25)),
            Msg::Out => self.view.with(|v| v.zoom_by(0.8)),
            Msg::Undo => {
                if let Some((id, xf)) = self.undo.pop() {
                    self.set_xf(id, xf);
                    let boxes = self.boxes();
                    self.view.with(|v| v.set_layers(boxes));
                    self.recomposite(1.0);
                }
            }
            Msg::KeepRatio(on) => self.view.with(|v| v.keep_ratio = on),
        }
        self.zoom = self.view.with(|v| v.zoom());
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        let sel = self.layers.iter().find(|l| Some(l.id) == self.selected);
        let info = match sel {
            Some(l) => format!(
                "{}: x {:.1}  y {:.1}  w {:.1}  h {:.1}  rot {:.1}°",
                l.name,
                l.xf.cx - l.xf.w / 2.0,
                l.xf.cy - l.xf.h / 2.0,
                l.xf.w,
                l.xf.h,
                l.xf.rot.to_degrees()
            ),
            None => "no layer selected".into(),
        };
        let mut list = div().flex_col().gap(1.0).w(px(180.0));
        for l in self.layers.iter().rev() {
            let msg = Msg::Pick(l.id);
            let b = if Some(l.id) == self.selected {
                button(l.name, msg).variant(Variant::Solid)
            } else {
                button(l.name, msg).variant(Variant::Ghost)
            };
            list = list.child(b);
        }
        div()
            .size(full())
            .flex_col()
            .child(
                div()
                    .flex_row()
                    .items_center()
                    .gap(2.0)
                    .p(1.5)
                    .child(button("Fit", Msg::Fit))
                    .child(button("1:1", Msg::Actual))
                    .child(button("+", Msg::In))
                    .child(button("-", Msg::Out))
                    .child(text(format!("{:.0} %", self.zoom * 100.0)))
                    .child(button("Undo", Msg::Undo))
                    .child(checkbox("Keep ratio", true, Msg::KeepRatio))
                    .child(text(info)),
            )
            .child(
                div()
                    .w(full())
                    .flex_1()
                    .flex_row()
                    .child(div().grow(1.0).h(full()).plug(self.view.clone()))
                    .child(div().p(2.0).child(list)),
            )
    }
}

fn main() {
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
    let view = ImageView::new(CW as f32, CH as f32).on_event(|e| Some(Msg::Canvas(e.clone())));
    let demo = Demo {
        view,
        layers,
        selected: None,
        undo: Vec::new(),
        zoom: 1.0,
    };
    let boxes = demo.boxes();
    demo.view.with(|v| v.set_layers(boxes));
    demo.recomposite(1.0);
    run("viewport", (1100, 720), demo).expect("window");
}
