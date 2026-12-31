# Node editor

`gui::nodes` is a node editor in the style of Blender's geometry nodes: boxes with typed
sockets, wires between them, pan and zoom, selection and undo. It is a **plugin** you wire onto
a `div`, not a widget your `view()` rebuilds:

```rust,ignore
use gui::nodes::{Event, NodeEditor};

// state
editor: NodeEditor<Msg>,

// setup
let editor = NodeEditor::new(graph).on_event(|e| match e {
    Event::Linked { link, .. } => Some(Msg::Linked(*link)),
    Event::Value { node, index, value } => Some(Msg::Value(*node, *index, *value)),
    _ => None,
});

// view
div().size(full()).plug(self.editor.clone())
```

## It owns its state

The editor keeps the graph, the view (pan, zoom), the selection and the undo history in a
handle you can clone. Pointer, wheel and key events go straight to it and it repaints itself
with `gui_core::request_repaint()`: **`update` and `view` do not run while the user pans,
zooms or drags.** Only the events you ask for become messages.

`NodeEditor::with(|canvas| ..)` reads or changes the canvas from the app at any time (add a
node, set values, select, `frame_all`). Use `canvas.add_node(..)` or `canvas.checkpoint()`
first if the change should be one undo step.

## Events

| Event | When |
|---|---|
| `Selected(ids)` | the selection changed |
| `Moved(ids)` | a drag moved nodes (the graph is already updated) |
| `Linked { link, replaced }` | a wire was made; `replaced` is the wire it displaced |
| `Unlinked(link)` | a wire was removed |
| `LinkRefused { from, to, error }` | dropped on a socket it cannot connect to |
| `LinkDropped { from, at }` | released on empty canvas: offer "add a node here" |
| `Removed { nodes, links }` | Delete/Backspace |
| `Value { node, index, value }` | a value bar was dragged |
| `Activated(id)` / `ValueActivated { .. }` | double click on a header / a value bar |
| `Replaced` | undo or redo changed the graph |
| `Button { node, index }` | a button field was pressed |
| `Choice { node, index, selected }` | a drop-down choice was made |
| `Color { node, index, color }` | a color field changed (sent while the picker is dragged) |
| `Text { node, index, value }` | a text field changed (sent on every edit) |
| `Muted(ids)` / `Collapsed(ids)` | `M` / `H` or the header arrow; read `Node::muted` / `Node::collapsed` |
| `Resized(id)` | a node was resized |
| `Number { node, index, value }` / `Toggled { .. }` | a number field was dragged / a check box flipped |
| `Added(ids)` | nodes were pasted, duplicated or picked from the menu |
| `RerouteAdded { node, replaced }` | Shift+click on a wire |

`Event` is `#[non_exhaustive]`: match it with a `_` arm.

## Fields: controls inside a node

A node can carry controls under its socket rows. The canvas draws them and handles the mouse and
keyboard; the values live in the graph (`Node::fields`), so you read them back from there.

```rust,ignore
NodeSpec::new("Controls")
    .input(Socket::new("In", FLOAT))
    .field(Field::text("Hello"))                       // one-line text box
    .field(Field::text_area("notes"))                  // multi-line, grows when resized
    .field(Field::button("Run"))                       // -> Event::Button
    .field(Field::dropdown(["Add", "Subtract"], 0))    // -> Event::Choice
    .field(Field::Color(rgb(0x3b82f6)))                // -> Event::Color
    .field(Field::Image(image))                        // scaled to fit, grows when resized
    .field(Field::number("Gain", 1.0, 0.0, 4.0))       // drag sideways -> Event::Number
    .field(Field::toggle("Enabled", true))             // -> Event::Toggled
```

- **Text**: click to edit, with a caret (click to place it, arrows, Home/End, Backspace/Delete,
  Ctrl+V). Enter or a click elsewhere commits, Esc cancels; in a text area Enter adds a line
  and Ctrl+Enter commits. While editing, every key goes to the text (`M`, `H`, Delete do not
  act on the nodes). One edit is one undo step.
- **Drop-down** and **color**: click opens a popup drawn over the canvas (it does not zoom
  with the graph, and closes on wheel, Esc or a click away). The color popup has a
  saturation/value square, a hue strip and eight preset swatches; one drag is one undo step.
  Hex entry is not there yet.
- **Image**: any `gui_core::Image`; the renderer caches it by `Image::id`.

Setting a field from the app is a plain edit through `NodeEditor::with(|c| ..)` and
`graph_mut()`.

## Numbers

A socket with a default value, and `Field::number` / `Field::integer`, are drawn as a Blender
style **number widget**: a dark rounded field with an arrow at each end, the value centered (or
the label left and the value right), and over a bounded range a fill showing where the value is.

- **drag** sideways to change it (Shift: ten times finer); a drag is one undo step
- **click an arrow** to step: 1 for integers, else a power of ten about a hundredth of the range
  (Shift: a tenth of that, Ctrl: ten times)
- **click without dragging** (or double-click) to **type** a value: everything is selected,
  digits and `. , - + e` are accepted, Enter, Tab or a click elsewhere commits (clamped to the
  range, rounded for integers), Esc cancels. Committing gives the usual `Event::Value` /
  `Event::Number`. A click elsewhere that commits a changed number only commits it, so the event
  is never lost.
- `Socket::int()` / `Field::integer` make it a whole-number widget; `flow` sets it for `Int`
  sockets.

Inputs sit **below** the outputs, as in Blender: output rows first, then one row per input.

In every text edit and number edit, **Ctrl+Z** undoes and **Ctrl+Y** / **Ctrl+Shift+Z** redoes
inside the box (a run of typing is one step; moving the caret, pasting or deleting starts a new
one). When the edit ends it is one step of the graph's own undo.

## Reroutes, muting, folding, resizing, multi-inputs

- **Reroute**: Shift+click a wire to put a reroute dot on it (it can be dragged at once). It
  has one input and one output and takes the wire's type. Drag a reroute to move it;
  Shift+drag pulls a new wire out of it. Make one yourself with `NodeSpec::reroute(ty)`.
- **Mute** (`M`): the selection is dimmed. The canvas only records `Node::muted`; what muting
  means (pass the first input through, skip the node) is up to your evaluator.
- **Collapse** (`H`, or the arrow in the header): the node folds to its header and its sockets
  gather on the header's edges; wires stay connected.
- **Resize**: drag the grip in the bottom-right corner. Width is free (at least 100); height
  only changes for nodes with a stretching field (text area, image), through `Node::extra_h`.
- **Multi-input**: `Socket::new(..).multi()` makes an input take any number of links (Join
  Geometry). Its dot becomes a pill that grows with its links and the wires fan out along it.
  Grabbing a multi-input starts a new wire instead of tearing one off; remove one with
  Ctrl+click on the wire.
- **Drop on a node**: releasing a wire over a node body (not a socket) connects it to the first
  free compatible socket.

## Graph rules

`Graph` enforces a valid graph so neither the canvas nor the app has to check: an input takes
one link (a new one replaces it), types must be compatible (`Canvas::set_compat`, default:
equal or `SocketType::ANY`), and links may not form a cycle. `Graph::topo_order()` gives an
evaluation order. Socket types are just numbers: the canvas compares and colors them, and what
they mean is up to the app. An input built with `Socket::value(v, range)` shows an editable
value bar until something is linked to it.

## Controls

The canvas has **its own keyboard realm** (`Element::own_keys`): while it has focus every key
goes to it, and the app's hotkeys and keymap do not run. Click outside it to give the keys back.

| Input | Action |
|---|---|
| Shift+A | add menu at the pointer: categories, with a search box (type to filter) |
| right-click empty canvas | the same add menu |
| right-click a node | node menu: duplicate, copy, cut, delete, mute, collapse |
| drop a wire on empty canvas | the add menu; the new node connects to the wire |
| X, Delete | delete the selection |
| Shift+D | duplicate (copies a little down and right, links among them kept) |
| Ctrl+C, Ctrl+X, Ctrl+V | copy, cut, paste with its corner at the pointer |
| M, H | mute, collapse the selection |
| Ctrl+A | select all |
| Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z | undo, redo (64 steps) |
| Home | frame all |
| Ctrl+G | group the selection |
| Ctrl+Alt+G | ungroup the selected groups |
| Tab | enter the selected group; with none selected, leave the one you are in |
| Esc | close a menu, cancel a drag, clear the selection |
| drag a socket | make a wire; dragging from a linked input picks the wire up |
| drag a node | move (every selected node) |
| drag empty canvas, or **middle-drag** | pan |
| Shift + drag empty canvas | box select |
| Shift + click | toggle in selection |
| wheel | zoom at the pointer; Shift+wheel pans up/down, Ctrl+wheel left/right |
| Ctrl + click a wire | remove it |
| Shift + click a wire | add a reroute |
| drag the bottom-right grip | resize |

In the add menu: Up/Down move, Right opens a category, Left closes it, Enter adds, Esc closes.
The menu is built from the **catalog** (`NodeEditor::catalog`, see below); with an empty
catalog it does not open. Menus and pickers are drawn at the canvas zoom (limited to 0.6 to
2.2 times) so they keep their proportion with the nodes.

In a text field: arrows, Home/End (Ctrl for the whole text), Shift+arrows select, Ctrl+A selects
all, Ctrl+C/X/V use the clipboard, double-click selects a word, drag selects, typing replaces
the selection.

## Groups

Like Blender's node groups. **Ctrl+G** wraps the selection in a group node: every link that
crosses the selection's border becomes a socket (one input per distinct source outside, one
output per distinct source inside; links among the nodes stay inside). **Tab** (or a double click
on its header) goes inside, where the group's own **Group Input** and **Group Output** nodes
stand for its sockets; **Tab** again, with nothing selected, comes out. **Ctrl+Alt+G** dissolves
a group and joins the wires back up. A breadcrumb shows where you are.

To add a socket to a group, drag a wire to the **empty socket** at the end of Group Input or
Group Output (or drag one out of it): it becomes a real socket named and typed after the other
end, and a new empty one appears. The group node follows when you leave. Sockets are only ever
added (removing one is not in the UI yet). The two interface nodes cannot be deleted, muted or
copied. Groups nest.

While inside, `Canvas::graph()` is the **inside**; the whole graph is `Canvas::root()` /
`with_root(|g| ..)`, `depth()` and `path()` say where the view is. Events carry no depth, so an
app with an evaluator tells it:

```rust,ignore
let path = editor.with(|c| c.path());
eval.apply_at(&path, &event);                       // marks the groups on the way too
editor.with(|c| {
    c.with_root(|root| eval.run(root, &reg));       // groups run on evaluators of their own
    eval.sync_previews_at(&c.path(), c.graph_mut(), &reg);
});
```

`Event::{Grouped, Ungrouped, Entered, Exited}` report the operations. As data, a group is a node
with `Role::Group(Box<Graph>)`; `Graph::{add_group, group, ungroup, sync_group,
add_interface_socket, group_io}` do the same without the canvas.

## Performance

Wires are `DrawCmd::Line` segments in the same instanced pipeline as boxes (about one per
10 px, 6 to 48 per wire). Nodes and wires outside the view are not emitted, and zoomed far out
nodes are plain boxes without text. Hit-testing and painting share one layout (`view`), so
they cannot disagree.

## The flow layer: registry, evaluator, standard nodes

The editor knows nothing about what nodes mean, and nothing limits the kinds of node: the app
defines them. `gui::nodes::flow` is an optional layer that makes that easy (and it is what the
add menu and the example use). It adds:

- **`DataType`** (`Float`, `Int`, `Bool`, `Text`, `Color`, `Image`, `Any`, `Custom(n)`) and
  `flow::compat` for `Canvas::set_compat`: equal types, `Any`, and the widenings Bool to Int to
  Float.
- **`Value`**, what flows on a wire (including `Image` and `Custom(Rc<dyn Any>)`).
- **`NodeImpl`**, the ComfyUI way to describe a node: a trait with `name`, `category`,
  `inputs() -> Vec<PortDef>`, `outputs()`, `fields()`, `manual()`, `thumbnail()` and
  `eval(&self, cx)`. The provider of the node owns the processing; the library supplies the
  plumbing. `Registry::register(MyNode)`.
- **`NodeDef`**: the same as plain data with an `eval` closure (a `NodeImpl` becomes one):
  name, category, typed inputs (with an optional value bar and min/max), outputs,
  starting fields. **`Registry`** holds them (a node's `kind` is its
  index); `registry.catalog()` is the add menu.
- **`Evaluator`**: `apply(&event)` marks what an editor event changed, `run(graph, &registry)`
  recomputes the dirty nodes and what is downstream, in topological order, and keeps the results
  (`output(node, i)`, `error(node)`). A muted node passes each input through to the output of the
  same type. `sync_previews` copies pictures into Image Preview nodes.
- **Manual nodes** (`NodeDef::manual()` / `NodeImpl::manual`): for a node that is too slow to
  recompute on every tweak. It gets a **Run** button, and changing its inputs or fields does not
  run it: `Evaluator::is_stale(node)` says its result is out of date, the old result stays on its
  outputs, and a press of the button (any `Event::Button` on it, or `Evaluator::press`) runs it
  and what is downstream.
- **Images: a thumbnail and the real thing.** `Value::Image` is always the full picture that
  flows between nodes. What a node *shows* is a `flow::thumbnail(&image, 256)` (averaged down,
  alpha-weighted, cached by picture id): Image Preview nodes and nodes marked
  `NodeDef::thumbnail()` (the shapes and the gradient) get one from `sync_previews`;
  `Evaluator::thumbnail_size(px)` changes the 256. Image processing stays in the app.
- **Groups** are evaluated by an evaluator per group node: values bound to Group Input go in,
  what arrives at Group Output comes out, and an error inside shows on the group.

```rust,ignore
let reg = Registry::with_std().add(
    NodeDef::new("Invert").category("Image")
        .input("Image", DataType::Image).output("Image", DataType::Image)
        .eval(|cx| {
            let img = cx.image(0).ok_or("no image")?;
            /* ... */
            cx.set(0, Value::Image(out));
            Ok(())
        }),
);
let editor = NodeEditor::new(graph).catalog(reg.catalog()).on_event(|e| Some(Msg::Editor(e.clone())));
editor.with(|c| c.set_compat(flow::compat));
// in update(): eval.apply(&e); editor.with(|c| { eval.run(c.graph(), &reg); eval.sync_previews(c.graph_mut(), &reg); });
```

`Registry::with_std()` has: **Input** Float, Integer, Boolean, String, Text Area, Color (number/text/color
fields); **Math** Math (an operation drop-down: add, subtract, multiply, divide, power, min, max,
modulo, sine, cosine, absolute, square root, round), Clamp, Mix; **Utility** Image Info (width,
height, aspect), Image Preview; **Shape** Rectangle, Circle, Polygon (anti-aliased images with a
fill and a background color); **Texture** Gradient (linear or radial).

Image **sources** (a file, the clipboard, a URL) and image **processing** are deliberately not
here: they need decoders, the OS or the network, which the library does not depend on. Register
them in the app as `NodeImpl`s (the example registers Checkerboard, Invert and a manual Box Blur); the
evaluator runs on the UI thread, so a slow node should hand its work to a thread and
`invalidate` itself when the result arrives.

## Limits

- The right button only opens menus (no right-drag gesture); there are no gesture shortcuts
  such as Blender's Ctrl+right-drag cut.
- Clipboard nodes stay inside the editor (copy in one window, paste in another is not there);
  pasting text from other apps into nodes is not supported.
- Painting has no text measurer, so right-aligned labels use an estimated width.
- Undo stores graph snapshots (cheap for hundreds of nodes, not for tens of thousands).
- No serialization (the library has no serde); `Graph` is plain data to save yourself.
- Fields are drawn and edited by the canvas, not the app's widget tree: text has no selection
  range, wrapping, IME or blinking caret yet, and the canvas takes plain keys while it has
  focus (so the app's single-key hotkeys do not fire then).
- While painting there is no text measurer: caret and click positions are measured in events,
  but right-aligned labels and button captions use an estimated width.

See `examples/nodes`.

## Writing your own plugin

`Element::on_aux_pointer` delivers the middle and right button (press, drag, release) and
`Element::own_keys` gives an element its own keyboard realm.

`Plugin<M>` is the public hook: `fn attach(self, el: Element<M>) -> Element<M>`, used as
`element.plug(p)`. Combine `Element::paint_with(|rect, out| ..)` (draw commands into the
element's rect; return `true` to be called again next frame), `Element::on_wheel_capture` (wheel
consumed without a message) and the pointer/key handlers. Call `gui_core::request_repaint()`
from a handler to repaint without rebuilding the view.


## Custom widgets in nodes

The built-in fields (text, button, dropdown, color, image, number, toggle) are a closed set. For
anything else (a curve, a gradient bar, a knob, a histogram) there is `Field::Custom`: **you draw
it and you handle its pointer input**, the canvas gives it a box inside the node, keeps the
pointer captured during a drag, and makes the undo step.

```rust,ignore
use std::{any::Any, rc::Rc};
use gui::nodes::{CustomWidget, Field, FieldPointer, Phase};

struct Bar;                                   // behavior only; no state of its own

impl CustomWidget for Bar {
    fn paint(&self, data: &dyn Any, r: Rect, zoom: f32, out: &mut Vec<DrawCmd>) {
        let v = *data.downcast_ref::<f32>().unwrap();
        // `r` is the box in the same pixels as the draw commands, `zoom` is px per graph unit
        out.push(fill(Rect { w: r.w * v, ..r }, accent()));
    }

    fn pointer(&self, data: &Rc<dyn Any>, ev: &FieldPointer) -> Option<Rc<dyn Any>> {
        if ev.phase == Phase::Up { return None; }
        let v = (ev.pos.0 / ev.size.0).clamp(0.0, 1.0);   // graph units from the field's top-left
        Some(Rc::new(v))                                  // the new data (None: unchanged)
    }
}

NodeSpec::new("Fade").field(Field::custom(Bar, 0.5f32, 30.0))   // 30 graph units tall
// .stretch() lets it grow when the node is resized taller
```

- **The data is the state.** It lives in the field (`Rc<dyn Any>`), is replaced and never mutated,
  and so undo, redo, copy and paste treat it like any other field. A pointer handler returns the
  new data; the canvas stores it.
- **One gesture, one undo step.** `Down`, every `Drag` and `Up` are one step. Esc during the
  drag puts the data back (and sends `Event::Replaced`).
- **Events:** `Event::Custom { node, index, done }`, with `done: false` while the gesture is going
  on (a preview) and `true` on release. Read the data with `CustomField::get::<T>()`, or in a
  node's processing with `ctx.custom::<T>(i)`.
- **Coordinates:** pointer positions are in graph units from the field's top-left, so they do not
  change with the zoom; `ev.size` is the field's size and `ev.zoom` the px per unit (a grab
  radius of 6 px is `6.0 / ev.zoom`). Painting gets the box in px already clipped to it.
- **Colors:** use the theme (`gui::widgets::theme`) so the widget follows theme changes.

Limits: no hover callback, no keyboard input and no text editing inside a custom field yet, and
no popups of its own.


## Evaluating on the app's side: `host::Scheduler`

The built-in `flow::Evaluator` computes inline, which is right for numbers and cheap values. For
nodes that take real time (image filters, GPU work, a model) the app wants threads, a pending
indicator, cancel, errors that stop what depends on them, and a fast preview before the exact
result. `gui::nodes::host::Scheduler` does that bookkeeping and **nothing else: no threads, no
evaluation**. You ask it for jobs, run them wherever you like, and report back.

```rust,ignore
use gui::nodes::host::{Quality, Scheduler};

// state: sched: Scheduler (with .manual(|n| ...) for nodes that wait for a button)

// editor event -> invalidate (the node and what is downstream; a running job is overtaken)
sched.apply(canvas.graph(), &event, Quality::Preview);

// start whatever can start (inputs done); each job is marked running
for job in sched.ready(canvas.graph()) {
    // `Value` holds Rc and is not Send: turn job.inputs into your own payloads first
    let (id, generation, scale) = (job.node, job.generation, job.scale);
    pool.spawn(move || {
        let result = run(job_payload, scale);              // your worker
        proxy.send(Msg::Done(id, generation, result));     // back to the UI thread
    });
}

// update
Msg::Done(id, generation, r) => { sched.complete(id, generation, r); }
// then run `ready` again (the next nodes may be unblocked) and show the state:
canvas.set_statuses(sched.statuses());
```

- **Generations.** Every invalidation or cancel bumps the node's generation; a `complete` or
  `progress` with an old one is ignored, so a slow worker cannot overwrite a newer result.
- **Failure and cancel.** A failed node shows a red dot and border; everything downstream becomes
  `Blocked` (orange) and is not handed out. `retry(graph, node)` schedules them again. `cancel`
  drops a running node (its late result is ignored; stopping the worker is yours) and blocks what
  follows; `cancel_all` cancels everything pending.
- **Preview, then exact.** Edits queue as `Quality::Preview` and the job carries
  `scale` (0.25 by default, `Scheduler::preview_scale`) so you can process a reduced picture. When
  the user has been idle for a moment, `refine(graph)` queues every finished preview again as
  `Quality::Exact`. Old results stay readable (`output`) while a node is pending: the image is
  out of date, not gone.
- **Manual nodes** (`Scheduler::manual`) wait for `press` and show a yellow dot (`Stale`); what is
  downstream of an unpressed one is not recomputed.
- **Progress.** `progress(node, generation, Some(0.4))` draws a strip under the node's header.
- **Marks on the canvas.** `Canvas::set_status` / `set_statuses` (type `Status`) draw: pending
  an amber ring, running a blue dot (plus a strip when the progress is known), failed a red dot
  and border, blocked an orange ring and border, stale a yellow dot, cancelled a gray dot. They
  are not part of the graph, so undo does not touch them, and only the root graph shows them.

Limits: group nodes are not entered (they are not scheduled), muted nodes pass through without a
job, and nothing here talks to threads or GPUs: that stays in the app.
