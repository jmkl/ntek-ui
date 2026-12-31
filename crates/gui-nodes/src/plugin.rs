//! The plugin: wires a [`Canvas`] onto an element and reports what the user did to the host
//! app through a callback.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gui_core::{AuxPhase, Modifiers, request_repaint};
use gui_ui::{Element, Plugin};

use crate::canvas::{Canvas, Event};
use crate::graph::Graph;
use crate::paint::{Style, paint};

type Callback<M> = Rc<dyn Fn(&Event) -> Option<M>>;

/// A node editor. It owns its canvas; clone the handle to keep one in the app and put another
/// on an element:
///
/// ```ignore
/// // in the app's state
/// editor: NodeEditor<Msg>,
/// // in `view`
/// div().size(full()).plug(self.editor.clone())
/// ```
///
/// Pointer, wheel and key events go straight to the canvas and the canvas repaints itself:
/// no `update` and no `view` run while the user pans, zooms or drags. Only the semantic
/// [`Event`]s that the app asked for with [`NodeEditor::on_event`] become messages.
pub struct NodeEditor<M> {
    canvas: Rc<RefCell<Canvas>>,
    style: Rc<RefCell<Option<Style>>>,
    mods: Rc<Cell<Modifiers>>,
    on_event: Option<Callback<M>>,
}

impl<M> Clone for NodeEditor<M> {
    fn clone(&self) -> Self {
        NodeEditor {
            canvas: self.canvas.clone(),
            style: self.style.clone(),
            mods: self.mods.clone(),
            on_event: self.on_event.clone(),
        }
    }
}

impl<M: 'static> Default for NodeEditor<M> {
    fn default() -> Self {
        NodeEditor::new(Graph::new())
    }
}

impl<M: 'static> NodeEditor<M> {
    /// An editor over `graph`.
    pub fn new(graph: Graph) -> Self {
        NodeEditor {
            canvas: Rc::new(RefCell::new(Canvas::new(graph))),
            style: Rc::new(RefCell::new(None)),
            mods: Rc::new(Cell::new(Modifiers::default())),
            on_event: None,
        }
    }

    /// Be told what the user does: the callback turns an [`Event`] into a message for the
    /// app's `update` (or `None` to ignore it). It may call [`NodeEditor::with`].
    pub fn on_event(mut self, f: impl Fn(&Event) -> Option<M> + 'static) -> Self {
        self.on_event = Some(Rc::new(f));
        self
    }

    /// The kinds of node the add menu (Shift+A, right-click) offers.
    pub fn catalog(self, catalog: crate::Catalog) -> Self {
        self.canvas.borrow_mut().set_catalog(catalog);
        self
    }

    /// Use these colors instead of the theme's (which follow theme changes).
    pub fn style(self, style: Style) -> Self {
        *self.style.borrow_mut() = Some(style);
        self
    }

    /// Read or change the canvas (graph, selection, view). Repaints if it changed.
    /// Do not call it from inside another `with` on the same editor.
    pub fn with<R>(&self, f: impl FnOnce(&mut Canvas) -> R) -> R {
        let mut c = self.canvas.borrow_mut();
        let r = f(&mut c);
        if c.take_dirty() {
            request_repaint();
            c.touch();
        }
        r
    }

    /// Run a canvas action for an input event: repaint if needed, then hand the event to the
    /// callback (after the canvas is released, so the callback may use the editor).
    fn run(&self, f: impl FnOnce(&mut Canvas) -> Option<Event>) -> Option<M> {
        let ev = {
            let mut c = self.canvas.borrow_mut();
            let ev = f(&mut c).or_else(|| c.take_late());
            if c.take_dirty() {
                request_repaint();
                c.touch();
            }
            ev
        };
        let cb = self.on_event.as_ref()?;
        cb(&ev?)
    }
}

impl<M: 'static> Plugin<M> for NodeEditor<M> {
    fn attach(self, el: Element<M>) -> Element<M> {
        let (e_down, e_drag, e_up, e_move, e_cancel, e_key, e_chr, e_aux) = (
            self.clone(),
            self.clone(),
            self.clone(),
            self.clone(),
            self.clone(),
            self.clone(),
            self.clone(),
            self.clone(),
        );
        let (cv, st) = (self.canvas.clone(), self.style.clone());
        let wheel = self.clone();
        el.focusable()
            // the canvas has hotkeys of its own: the app's never run while it has focus
            .own_keys()
            .paint_with(move |rect, out| {
                let mut c = cv.borrow_mut();
                c.size = (rect.w, rect.h);
                let style = st.borrow().clone().unwrap_or_else(Style::themed);
                paint(&c, &style, rect, out);
                // painting shows the current state: whatever was dirty is now on screen
                c.take_dirty();
                false
            })
            .on_pointer_down(move |p| {
                e_down.mods.set(p.mods);
                e_down.run(|c| {
                    c.size = p.size;
                    c.pointer_down((p.local.x, p.local.y), p.mods, p.click_count)
                })
            })
            .on_pointer_drag(move |p| {
                e_drag.mods.set(p.mods);
                e_drag.run(|c| c.pointer_drag((p.local.x, p.local.y), p.mods))
            })
            .on_pointer_up(move |p| e_up.run(|c| c.pointer_up((p.local.x, p.local.y))))
            .on_pointer_cancel(move || {
                e_cancel.run(|c| {
                    c.cancel();
                    None
                })
            })
            .on_mouse_move(move |p| {
                e_move.mods.set(p.mods);
                e_move.run(|c| {
                    c.pointer_move((p.local.x, p.local.y));
                    None
                })
            })
            .on_wheel_capture(move |dx, dy| {
                let mods = wheel.mods.get();
                wheel.run(|c| {
                    c.wheel(dx, dy, mods);
                    None
                });
                true
            })
            .on_key_down(move |k| e_key.run(|c| c.key_down(k)))
            .on_char(move |ch| e_chr.run(|c| c.char_input(ch)))
            .on_aux_pointer(move |e| {
                let p = (e.pointer.local.x, e.pointer.local.y);
                e_aux.mods.set(e.pointer.mods);
                e_aux.run(|c| {
                    match e.phase {
                        AuxPhase::Down => {
                            c.size = e.pointer.size;
                            c.aux_down(e.button, p)
                        }
                        AuxPhase::Drag => c.aux_drag(p),
                        AuxPhase::Up => c.aux_up(p),
                    }
                    None
                })
            })
    }
}
