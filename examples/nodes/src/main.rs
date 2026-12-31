//! A node editor wired onto a div, with the standard dataflow nodes and one of the app's own.
//!
//! The editor owns its state and repaints itself; the app hears the events it asks for,
//! recomputes what changed with the evaluator, and shows pictures in Image Preview nodes.
//!
//! Keys (the canvas has its own keyboard realm): Shift+A add menu, right-click menu, middle
//! drag pans, wheel zooms, X/Delete delete, Shift+D duplicate, Ctrl+C/X/V copy/cut/paste, M
//! mute, H collapse, Ctrl+G group, Ctrl+Alt+G ungroup, Tab enter/leave a group, Shift+click a wire adds a reroute, drag a corner to resize, Ctrl+Z undo.

use gui::nodes::flow::{
    self, Ctx, DataType, Evaluator, NodeDef, NodeImpl, PortDef, Registry, Value, make_image,
};
use gui::nodes::{Event, Graph, NodeEditor, Port};
use gui::prelude::*;

struct Demo {
    editor: NodeEditor<Msg>,
    reg: Registry,
    eval: Evaluator,
    last: String,
}

#[derive(Clone)]
enum Msg {
    Editor(Event),
}

/// Nodes of the app's own: image processing and sources live here, not in the library.
fn registry() -> Registry {
    Registry::with_std()
        .add(
            // a stand-in for "Load Image": a real one decodes the file named in its text box
            // (or reads the clipboard, or fetches a URL) and sets the output to that picture
            NodeDef::new("Checkerboard")
                .category("Input")
                .keywords("image source test")
                .input_value("Size", DataType::Int, 8.0, (1.0, 64.0))
                .output("Image", DataType::Image)
                .eval(|cx| {
                    let (n, side) = (cx.int(0).max(1) as u32, 128u32);
                    let mut px = Vec::with_capacity((side * side * 4) as usize);
                    for y in 0..side {
                        for x in 0..side {
                            let v = if (x / n + y / n) % 2 == 0 { 230 } else { 40 };
                            px.extend([v, v, v, 255]);
                        }
                    }
                    cx.set(0, Value::Image(make_image(side, side, px)));
                    Ok(())
                }),
        )
        .register(Invert)
        .register(BoxBlur)
}

/// A node written the ComfyUI way: say what goes in and out, then compute.
struct Invert;

impl NodeImpl for Invert {
    fn name(&self) -> String {
        "Invert".into()
    }
    fn category(&self) -> String {
        "Image".into()
    }
    fn keywords(&self) -> String {
        "negative".into()
    }
    fn inputs(&self) -> Vec<PortDef> {
        vec![PortDef::new("Image", DataType::Image)]
    }
    fn outputs(&self) -> Vec<PortDef> {
        vec![PortDef::new("Image", DataType::Image)]
    }
    fn eval(&self, cx: &mut Ctx) -> Result<(), String> {
        let img = cx.image(0).ok_or("no image")?;
        let mut px = (*img.rgba).clone();
        for p in px.chunks_exact_mut(4) {
            p[0] = 255 - p[0];
            p[1] = 255 - p[1];
            p[2] = 255 - p[2];
        }
        let out = make_image(img.width, img.height, px);
        cx.set(0, Value::Image(out));
        Ok(())
    }
}

/// A slow filter: `manual`, so it runs when its Run button is pressed, not on every tweak.
struct BoxBlur;

impl NodeImpl for BoxBlur {
    fn name(&self) -> String {
        "Box Blur".into()
    }
    fn category(&self) -> String {
        "Image".into()
    }
    fn inputs(&self) -> Vec<PortDef> {
        vec![
            PortDef::new("Image", DataType::Image),
            PortDef::new("Radius", DataType::Int).value(4.0, (1.0, 32.0)),
        ]
    }
    fn outputs(&self) -> Vec<PortDef> {
        vec![PortDef::new("Image", DataType::Image)]
    }
    fn manual(&self) -> bool {
        true
    }
    fn thumbnail(&self) -> bool {
        true
    }
    fn eval(&self, cx: &mut Ctx) -> Result<(), String> {
        let img = cx.image(0).ok_or("no image")?;
        let r = cx.int(1).clamp(1, 32) as i64;
        let (w, h) = (img.width as i64, img.height as i64);
        let mut out = vec![0u8; img.rgba.len()];
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0u32; 4];
                let mut n = 0;
                for yy in (y - r).max(0)..=(y + r).min(h - 1) {
                    for xx in (x - r).max(0)..=(x + r).min(w - 1) {
                        let i = ((yy * w + xx) * 4) as usize;
                        for k in 0..4 {
                            sum[k] += img.rgba[i + k] as u32;
                        }
                        n += 1;
                    }
                }
                let o = ((y * w + x) * 4) as usize;
                for k in 0..4 {
                    out[o + k] = (sum[k] / n) as u8;
                }
            }
        }
        cx.set(0, Value::Image(make_image(img.width, img.height, out)));
        Ok(())
    }
}

fn name_of(reg: &Registry, name: &str) -> u32 {
    (0..64u32)
        .find(|k| reg.def(*k).is_some_and(|d| d.name == name))
        .expect("registered")
}

fn graph(reg: &Registry) -> Graph {
    let mut g = Graph::new();
    let mut add = |name: &str, x: f32, y: f32| {
        let k = name_of(reg, name);
        g.add(reg.spec(k).expect("kind").at(x, y))
    };
    let grad = add("Gradient", 40.0, 40.0);
    let inv = add("Invert", 300.0, 60.0);
    let prev = add("Image Preview", 520.0, 20.0);
    let checker = add("Checkerboard", 40.0, 320.0);
    let circle = add("Circle", 300.0, 300.0);
    let f = add("Float", 40.0, 520.0);
    let m = add("Math", 300.0, 520.0);
    let port = |node, dir, index| Port { node, dir, index };
    use gui::nodes::Dir::{In, Out};
    let _ = g.link(port(grad, Out, 0), port(inv, In, 0), &flow::compat);
    let _ = g.link(port(inv, Out, 0), port(prev, In, 0), &flow::compat);
    let _ = g.link(port(f, Out, 0), port(m, In, 0), &flow::compat);
    let _ = (checker, circle);
    g
}

impl Demo {
    /// Recompute what changed and refresh the preview nodes.
    fn recompute(&mut self) {
        let (eval, reg) = (&mut self.eval, &self.reg);
        self.editor.with(|c| {
            // the evaluator wants the whole graph; the canvas may be inside a group
            c.with_root(|root| eval.run(root, reg));
            let path = c.path();
            if eval.sync_previews_at(&path, c.graph_mut(), reg) {
                c.touch();
            }
        });
    }
}

impl App for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        let Msg::Editor(e) = msg;
        let path = self.editor.with(|c| c.path());
        self.eval.apply_at(&path, &e);
        self.recompute();
        let s = format!("{e:?}");
        self.last = s.chars().take(90).collect();
    }

    fn view(&self, _cx: &ViewCx) -> Element<Msg> {
        div()
            .size(full())
            .flex_col()
            .child(
                div().p(2.0).child(text(format!(
                    "{}    (Shift+A or right-click: add. M mute, H fold, Shift+D duplicate, Shift+click a wire: reroute)",
                    self.last
                ))),
            )
            .child(div().w(full()).flex_1().plug(self.editor.clone()))
    }
}

fn main() {
    let reg = registry();
    let editor = NodeEditor::new(graph(&reg))
        .catalog(reg.catalog())
        .on_event(|e| Some(Msg::Editor(e.clone())));
    editor.with(|c| c.set_compat(flow::compat));
    let mut demo = Demo {
        editor,
        reg,
        eval: Evaluator::new(),
        last: String::from("ready"),
    };
    demo.recompute();
    run("nodes", (1200, 760), demo).expect("window");
}
