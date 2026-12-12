//! Text editing: `TextField` (the model: text, caret, selection, scroll) and the widgets built
//! on it, `text_input` (one line) and `text_area` (wrapped, several lines).
//!
//! The field lives in your `App` like any other state; the widgets are functions of it and
//! report every edit as a *new* field value:
//!
//! ```ignore
//! enum Msg { Name(TextField) }
//! // update: Msg::Name(f) => self.name = f,
//! // view:   text_input(&self.name, Msg::Name).placeholder("Your name").build()
//! ```
//!
//! Supported: typing, selection (shift + arrows, mouse drag, double click = word, triple
//! click = line), word jumps (ctrl), Home/End, Up/Down/PageUp/PageDown in areas, Backspace /
//! Delete, clipboard (ctrl+C/X/V/A), horizontal / vertical scrolling that follows the caret.
//! Not yet: undo/redo, IME composition, grapheme clusters (a caret step is one `char`), caret
//! blinking, right-to-left text.

use std::ops::Range;
use std::rc::Rc;

use gui_core::{
    Color, CursorIcon, Key, KeyEvent, PointerEvent, TextLayout, TextMeasure, clipboard_text,
    handler_size, set_clipboard_text, with_text_font,
};
use gui_style::{SCALE, Styled};
use gui_ui::{Element, Widget, WidgetCx, div, text};

use crate::built::{Built, WidgetExt};
use crate::theme as t;

/// Space between the field's edge and its text.
#[cfg(test)]
const PAD_X: f32 = 8.0;
#[cfg(test)]
const PAD_Y: f32 = 6.0;
const CARET_W: f32 = 1.5;
const DEFAULT_AREA_WIDTH: f32 = 320.0;

// ------------------------------------------------------------------------ model

/// Editable text with a caret and an optional selection. All indices are byte offsets on
/// `char` boundaries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextField {
    text: String,
    caret: usize,
    anchor: usize,
    /// content offset in px: x scrolls inputs, y scrolls areas
    scroll: (f32, f32),
    /// x the caret keeps while moving over lines of different length with Up/Down
    goal_x: Option<f32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Space,
    Newline,
    Word,
    Other,
}

fn class(c: char) -> Class {
    if c == '\n' {
        Class::Newline
    } else if c.is_whitespace() {
        Class::Space
    } else if c.is_alphanumeric() || c == '_' {
        Class::Word
    } else {
        Class::Other
    }
}

impl TextField {
    /// A field holding `text`, caret at the end.
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let n = text.len();
        TextField {
            text,
            caret: n,
            anchor: n,
            scroll: (0.0, 0.0),
            goal_x: None,
        }
    }

    /// The whole text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// No text at all.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    /// Caret position as a byte index into `text()`.
    pub fn caret(&self) -> usize {
        self.caret
    }

    /// The selected byte range, if any.
    pub fn selection(&self) -> Option<Range<usize>> {
        (self.caret != self.anchor)
            .then(|| self.caret.min(self.anchor)..self.caret.max(self.anchor))
    }

    /// The selected text, or "" with no selection.
    pub fn selected_text(&self) -> &str {
        self.selection().map_or("", |r| &self.text[r])
    }

    /// Replace everything; the caret goes to the end.
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.caret = self.text.len();
        self.anchor = self.caret;
        self.scroll = (0.0, 0.0);
        self.goal_x = None;
    }

    /// Select the whole text, caret at the end.
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
        self.goal_x = None;
    }

    /// Move the caret to `idx` (clamped, snapped to a char boundary); `extend` keeps the
    /// anchor so the range between them becomes the selection.
    pub fn set_caret(&mut self, idx: usize, extend: bool) {
        self.caret = self.snap(idx);
        if !extend {
            self.anchor = self.caret;
        }
        self.goal_x = None;
    }

    /// Select the byte range `r`.
    pub fn select(&mut self, r: Range<usize>) {
        self.anchor = self.snap(r.start);
        self.caret = self.snap(r.end);
        self.goal_x = None;
    }

    /// Replace the selection (or insert at the caret) with `s`.
    pub fn insert(&mut self, s: &str) {
        let (a, b) = self.range();
        self.text.replace_range(a..b, s);
        self.caret = a + s.len();
        self.anchor = self.caret;
        self.goal_x = None;
    }

    /// Delete the selection, or the char (`word`: the word) before the caret.
    pub fn backspace(&mut self, word: bool) {
        if self.selection().is_none() {
            let from = if word {
                self.word_left(self.caret)
            } else {
                self.prev_boundary(self.caret)
            };
            self.anchor = from;
        }
        self.insert("");
    }

    /// Delete the selection, or the char (`word`: the word) after the caret.
    pub fn delete(&mut self, word: bool) {
        if self.selection().is_none() {
            let to = if word {
                self.word_right(self.caret)
            } else {
                self.next_boundary(self.caret)
            };
            self.anchor = to;
        }
        self.insert("");
    }

    fn range(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    fn snap(&self, idx: usize) -> usize {
        let mut i = idx.min(self.text.len());
        while !self.text.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    fn prev_boundary(&self, i: usize) -> usize {
        self.text[..i]
            .char_indices()
            .next_back()
            .map_or(0, |(p, _)| p)
    }

    fn next_boundary(&self, i: usize) -> usize {
        self.text[i..]
            .chars()
            .next()
            .map_or(i, |c| i + c.len_utf8())
    }

    /// Start of the word at or before `i`: skip spaces going left, then one run of one kind.
    fn word_left(&self, i: usize) -> usize {
        let before: Vec<(usize, char)> = self.text[..i].char_indices().collect();
        let mut k = before.len();
        while k > 0 && class(before[k - 1].1) == Class::Space {
            k -= 1;
        }
        if k > 0 {
            let c = class(before[k - 1].1);
            if c == Class::Newline {
                k -= 1;
            } else {
                while k > 0 && class(before[k - 1].1) == c {
                    k -= 1;
                }
            }
        }
        before.get(k).map_or(i, |&(p, _)| p)
    }

    /// Start of the next word: finish the current run, then skip spaces.
    fn word_right(&self, i: usize) -> usize {
        let mut it = self.text[i..].char_indices().peekable();
        let Some(&(_, first)) = it.peek() else {
            return i;
        };
        let c = class(first);
        if c == Class::Newline {
            return i + 1;
        }
        if c != Class::Space {
            while it.next_if(|&(_, ch)| class(ch) == c).is_some() {}
        }
        while it.next_if(|&(_, ch)| class(ch) == Class::Space).is_some() {}
        it.peek().map_or(self.text.len(), |&(p, _)| i + p)
    }

    /// The word (or space / punctuation run) around `i`.
    fn word_range(&self, i: usize) -> Range<usize> {
        let at = self.text[i..]
            .chars()
            .next()
            .or_else(|| self.text[..i].chars().next_back());
        let Some(c) = at.map(class) else { return i..i };
        if c == Class::Newline {
            return i..i;
        }
        let mut a = i;
        while let Some(ch) = self.text[..a].chars().next_back() {
            if class(ch) != c {
                break;
            }
            a -= ch.len_utf8();
        }
        let mut b = i;
        while let Some(ch) = self.text[b..].chars().next() {
            if class(ch) != c {
                break;
            }
            b += ch.len_utf8();
        }
        a..b
    }

    /// The paragraph (between newlines) around `i`.
    fn paragraph_range(&self, i: usize) -> Range<usize> {
        let a = self.text[..i].rfind('\n').map_or(0, |p| p + 1);
        let b = self.text[i..].find('\n').map_or(self.text.len(), |p| i + p);
        a..b
    }

    fn move_to(&mut self, idx: usize, extend: bool) {
        self.set_caret(idx, extend);
    }

    /// Up / Down over visual lines, keeping the horizontal position.
    fn move_vertical(
        &mut self,
        down: bool,
        n: usize,
        extend: bool,
        size: f32,
        wrap: Option<f32>,
        m: &mut dyn TextMeasure,
    ) {
        let lay = m.layout(&self.text, size, wrap);
        let (line, col) = lay.locate(self.caret);
        let x = match self.goal_x {
            Some(x) => x,
            None => m.caret_x(&lay.lines[line], size, col),
        };
        let idx = if down && line + n >= lay.lines.len() {
            self.text.len()
        } else if !down && line < n {
            0
        } else {
            let target = if down { line + n } else { line - n };
            let col = m.index_at(&lay.lines[target], size, x);
            lay.offset(target, col)
        };
        self.caret = self.snap(idx);
        if !extend {
            self.anchor = self.caret;
        }
        self.goal_x = Some(x);
    }
}

// -------------------------------------------------------------------- key / pointer logic

/// What the editing logic needs to know about the widget it serves.
#[derive(Clone, Copy)]
struct Env {
    multiline: bool,
    size: f32,
    /// outer size of the field, logical px (0 when unknown)
    boxed: (f32, f32),
    /// padding (x, y), px
    pad: (f32, f32),
}

impl Env {
    fn inner_w(&self) -> f32 {
        (self.boxed.0 - 2.0 * self.pad.0).max(1.0)
    }

    fn inner_h(&self) -> f32 {
        (self.boxed.1 - 2.0 * self.pad.1).max(1.0)
    }

    /// Wrap width for areas; inputs never wrap.
    fn wrap(&self) -> Option<f32> {
        (self.multiline && self.boxed.0 > 0.0).then(|| self.inner_w())
    }

    /// Lines of `f` as displayed.
    fn lay(&self, f: &TextField, m: &mut dyn TextMeasure) -> TextLayout {
        if self.multiline {
            m.layout(&f.text, self.size, self.wrap())
        } else {
            let one = f.text.replace('\n', " "); // same byte length: indices stay valid
            let w = m.measure(&one, self.size);
            TextLayout {
                lines: vec![one],
                starts: vec![0],
                width: w.0,
                line_height: w.1.max(m.measure("Ag", self.size).1),
            }
        }
    }
}

/// Clean text coming from the clipboard for this kind of field.
fn sanitize_paste(s: &str, multiline: bool) -> String {
    s.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter_map(|c| match c {
            '\n' if multiline => Some('\n'),
            '\n' | '\t' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect()
}

/// Apply a key press. `false`: not ours (Tab, Esc, shortcuts of the app, plain characters,
/// which arrive separately through the char handler).
fn apply_key(f: &mut TextField, k: &KeyEvent, env: &Env, m: &mut dyn TextMeasure) -> bool {
    let (shift, ctrl, alt) = (k.mods.shift, k.mods.ctrl, k.mods.alt);
    if ctrl && alt {
        return false; // AltGr: the typed character comes through the char handler
    }
    match k.key {
        Key::Char(c) if ctrl => match c {
            'a' => f.select_all(),
            'c' => {
                if f.selection().is_some() {
                    set_clipboard_text(f.selected_text());
                }
            }
            'x' => {
                if f.selection().is_some() {
                    set_clipboard_text(f.selected_text());
                    f.insert("");
                }
            }
            'v' => {
                if let Some(s) = clipboard_text() {
                    f.insert(&sanitize_paste(&s, env.multiline));
                }
            }
            _ => return false,
        },
        Key::Left | Key::Right if ctrl => {
            let to = if k.key == Key::Left {
                f.word_left(f.caret)
            } else {
                f.word_right(f.caret)
            };
            f.move_to(to, shift);
        }
        Key::Left | Key::Right => {
            let left = k.key == Key::Left;
            match f.selection() {
                // with a selection the arrow collapses it to the matching edge
                Some(r) if !shift => f.move_to(if left { r.start } else { r.end }, false),
                _ => {
                    let to = if left {
                        f.prev_boundary(f.caret)
                    } else {
                        f.next_boundary(f.caret)
                    };
                    f.move_to(to, shift);
                }
            }
        }
        Key::Home | Key::End => {
            let home = k.key == Key::Home;
            let to = if ctrl || !env.multiline {
                if home { 0 } else { f.text.len() }
            } else {
                let lay = env.lay(f, m);
                let (line, _) = lay.locate(f.caret);
                lay.offset(line, if home { 0 } else { usize::MAX })
            };
            f.move_to(to, shift);
        }
        Key::Up | Key::Down if env.multiline => {
            f.move_vertical(k.key == Key::Down, 1, shift, env.size, env.wrap(), m);
        }
        Key::PageUp | Key::PageDown if env.multiline => {
            let lh = env.lay(f, m).line_height.max(1.0);
            let n = ((env.inner_h() / lh).floor() as usize).max(1);
            f.move_vertical(k.key == Key::PageDown, n, shift, env.size, env.wrap(), m);
        }
        // a single line has no vertical movement, but the key is still ours (no page scroll)
        Key::Up | Key::Down | Key::PageUp | Key::PageDown => {}
        Key::Backspace => f.backspace(ctrl),
        Key::Delete => f.delete(ctrl),
        Key::Enter if env.multiline => f.insert("\n"),
        _ => return false,
    }
    true
}

/// Scroll so the caret is inside the visible area.
fn ensure_visible(f: &mut TextField, env: &Env, m: &mut dyn TextMeasure) {
    if env.boxed.0 <= 0.0 {
        return;
    }
    let lay = env.lay(f, m);
    let (line, col) = lay.locate(f.caret);
    let cx = m.caret_x(&lay.lines[line], env.size, col);
    if env.multiline {
        let (top, h) = (line as f32 * lay.line_height, env.inner_h());
        let mut sy = f.scroll.1;
        if top + lay.line_height - sy > h {
            sy = top + lay.line_height - h;
        }
        if top < sy {
            sy = top;
        }
        f.scroll = (0.0, sy.clamp(0.0, (lay.height() - h).max(0.0)));
    } else {
        let w = env.inner_w();
        let mut sx = f.scroll.0;
        if cx + CARET_W - sx > w {
            sx = cx + CARET_W - w;
        }
        if cx < sx {
            sx = cx;
        }
        f.scroll = (sx.clamp(0.0, (lay.width + CARET_W - w).max(0.0)), 0.0);
    }
}

/// Byte offset under a pointer position (local to the field).
fn index_at_point(f: &TextField, env: &Env, e: &PointerEvent, m: &mut dyn TextMeasure) -> usize {
    let x = e.local.x - env.pad.0 + f.scroll.0;
    let y = e.local.y - env.pad.1 + f.scroll.1;
    let lay = env.lay(f, m);
    let line = ((y / lay.line_height.max(1.0)).floor().max(0.0) as usize)
        .min(lay.lines.len().saturating_sub(1));
    let col = m.index_at(&lay.lines[line], env.size, x);
    lay.offset(line, col)
}

// -------------------------------------------------------------------------- widgets

/// Builder for a text field widget. `text_input` and `text_area` are the usual entry points.
pub struct TextInput<M> {
    field: TextField,
    on_change: Rc<dyn Fn(TextField) -> M>,
    multiline: bool,
    placeholder: String,
    rows: usize,
    width: Option<f32>,
    on_submit: Option<Rc<dyn Fn() -> M>>,
    highlight: Option<Highlighter>,
}

/// Colors for ranges of a text: `(byte range, color)`, in any order, for the parts that should differ from the
/// normal text color. See `Built::highlight`.
pub type Highlighter = Rc<dyn Fn(&str) -> Vec<(Range<usize>, Color)>>;

/// One-line input. Enter does nothing unless you set `.on_submit(..)`.
#[track_caller]
pub fn text_input<M: 'static>(
    field: &TextField,
    on_change: impl Fn(TextField) -> M + 'static,
) -> Built<TextInput<M>, M> {
    TextInput::new(field, on_change, false).build()
}

/// Wrapping multi-line input. Give it a `.width(px)`: the text wraps at that width (the
/// default is 320 px); in responsive layouts compute it from `ViewCx`.
#[track_caller]
pub fn text_area<M: 'static>(
    field: &TextField,
    on_change: impl Fn(TextField) -> M + 'static,
) -> Built<TextInput<M>, M> {
    TextInput::new(field, on_change, true).build()
}

impl<M: 'static> TextInput<M> {
    fn new(
        field: &TextField,
        on_change: impl Fn(TextField) -> M + 'static,
        multiline: bool,
    ) -> Self {
        TextInput {
            field: field.clone(),
            on_change: Rc::new(on_change),
            multiline,
            placeholder: String::new(),
            rows: 4,
            width: None,
            on_submit: None,
            highlight: None,
        }
    }
}

impl<M: 'static> Built<TextInput<M>, M> {
    /// Hint shown while the field is empty.
    pub fn placeholder(mut self, s: impl Into<String>) -> Self {
        self.widget.placeholder = s.into();
        self
    }

    /// Visible lines of an area (default 4).
    pub fn rows(mut self, n: usize) -> Self {
        self.widget.rows = n.max(1);
        self
    }

    /// Outer width in px. Inputs fill their parent when unset.
    pub fn width(mut self, px: f32) -> Self {
        self.widget.width = Some(px);
        self
    }

    /// Color parts of the text, for a code editor: `f` gets the whole text and returns `(byte range, color)`
    /// pairs (anything not listed keeps the normal color). It runs on every view of the input, so keep it
    /// linear in the text. Ranges must fall on `char` boundaries; overlaps are resolved first-come.
    ///
    /// Use a fixed-width `.font_family("Consolas")` so that colored parts line up with the caret.
    pub fn highlight(mut self, f: impl Fn(&str) -> Vec<(Range<usize>, Color)> + 'static) -> Self {
        self.widget.highlight = Some(Rc::new(f));
        self
    }

    /// Message for Enter in a one-line input.
    pub fn on_submit(mut self, msg: M) -> Self
    where
        M: Clone,
    {
        self.widget.on_submit = Some(Rc::new(move || msg.clone()));
        self
    }
}

impl<M: 'static> Widget<M> for TextInput<M> {
    /// Text size, font and padding come from where the input sits (density, `.text_size(..)`
    /// and fonts set on it or an ancestor); `.disabled(true)`, `.autofocus(true)` and
    /// `.focus_name(..)` are the element's own.
    fn view(self, cx: &WidgetCx) -> Element<M> {
        let sp = t::spec(cx);
        let size = t::body_size(cx);
        let pad = sp.input_pad;
        let disabled = cx.disabled();
        let font = cx.font();
        let font_key = gui_core::font::key(font);
        let _ = font_key;
        let TextInput {
            field,
            on_change,
            multiline,
            placeholder,
            rows,
            width,
            on_submit,
            highlight,
        } = self;
        // geometry at view time: line height and where the lines break
        let outer_w = if multiline {
            Some(width.unwrap_or(DEFAULT_AREA_WIDTH))
        } else {
            width
        };
        let env_at = move |boxed: (f32, f32)| Env {
            multiline,
            size,
            boxed,
            pad,
        };
        let measured = with_text_font(font, |m| {
            let e = env_at((outer_w.unwrap_or(0.0), 0.0));
            let lay = e.lay(&field, m);
            let sel: Vec<Option<(f32, f32)>> = selection_spans(&field, &lay, size, m);
            let caret = {
                let (line, col) = lay.locate(field.caret);
                (line, m.caret_x(&lay.lines[line], size, col))
            };
            let runs = highlight
                .as_ref()
                .map(|h| color_runs(&field.text, &lay, &h(&field.text), size, m));
            (lay, sel, caret, runs)
        });
        let line_h = measured
            .as_ref()
            .map_or(size * 1.3, |(l, _, _, _)| l.line_height);
        let view_h = if multiline {
            rows as f32 * line_h
        } else {
            line_h
        };
        let (sx, sy) = field.scroll;

        // the clipped area the text lives in; children are placed absolutely inside it
        let mut viewport = div()
            .flex_grow(1.0)
            .basis(0.0)
            .h_px(view_h)
            .overflow_hidden();
        if let Some((lay, sel, (caret_line, caret_x), runs)) = &measured {
            let empty = field.text.is_empty();
            for (i, span) in sel.iter().enumerate() {
                if let Some((x0, x1)) = span {
                    viewport = viewport.child(
                        div()
                            .absolute()
                            .left((x0 - sx) / SCALE)
                            .top((i as f32 * line_h - sy) / SCALE)
                            .w_px((x1 - x0).max(2.0))
                            .h_px(line_h)
                            .bg(t::surface_hover())
                            .focus_inside(|s| s.bg(t::accent().with_alpha(0.45))),
                    );
                }
            }
            if empty && !placeholder.is_empty() {
                viewport = viewport.child(
                    text(placeholder.clone())
                        .nowrap()
                        .absolute()
                        .left(0.0)
                        .top(0.0)
                        .text_size(size)
                        .text_color_themed(t::disabled_text(), 0.5),
                );
            }
            for (i, line) in lay.lines.iter().enumerate() {
                if line.is_empty() {
                    continue;
                }
                if let Some(runs) = runs {
                    // colored: one text per run, each at its measured x
                    for (piece, x, color) in &runs[i] {
                        viewport = viewport.child(
                            text(piece.clone())
                                .nowrap()
                                .absolute()
                                .left((x - sx) / SCALE)
                                .top((i as f32 * line_h - sy) / SCALE)
                                .text_size(size)
                                .text_color_themed(color.unwrap_or(if disabled { t::disabled_text() } else { t::text() }), if disabled { 0.5 } else { 1.0 }),
                        );
                    }
                    continue;
                }
                viewport = viewport.child(
                    text(line.clone())
                        .nowrap()
                        .absolute()
                        .left(-sx / SCALE)
                        .top((i as f32 * line_h - sy) / SCALE)
                        .text_size(size)
                        .text_color_themed(
                            if disabled {
                                t::disabled_text()
                            } else {
                                t::text()
                            },
                            if disabled { 0.5 } else { 1.0 },
                        ),
                );
            }
            // the caret only shows while the field has focus
            viewport = viewport.child(
                div()
                    .absolute()
                    .left((caret_x - sx) / SCALE)
                    .top((*caret_line as f32 * line_h - sy) / SCALE)
                    .w_px(CARET_W)
                    .h_px(line_h)
                    .bg(Color::TRANSPARENT)
                    .focus_inside(|s| s.bg(t::text())),
            );
        }

        let outer = div()
            .flex_row()
            .px(pad.0 / SCALE)
            .py(pad.1 / SCALE)
            .h_px(view_h + 2.0 * pad.1)
            // a tall field (text area) keeps modest corners; capsules only suit one line
            .rounded(if crate::hyper::active() && view_h > 40.0 { 3.0 } else { t::radius_field() })
            .bg(if crate::hyper::active() {
                crate::hyper::control_fill()
            } else {
                t::surface_deep()
            })
            .border(1.0)
            .border_color(if crate::hyper::active() {
                crate::hyper::specular()
            } else {
                t::border()
            })
            .hover(|s| s.border_color(t::border_hi()))
            .focus(|s| s.border_color(t::accent()))
            .transition(130.0)
            .when_disabled(|s| s.bg(t::surface_lo()))
            .cursor(CursorIcon::Text)
            .focusable()
            .child(viewport);
        let outer = match outer_w {
            Some(w) => outer.w_px(w),
            None => outer.w_full(),
        };

        let f_key = field.clone();
        let (oc_key, oc_char, oc_down, oc_drag) = (
            on_change.clone(),
            on_change.clone(),
            on_change.clone(),
            on_change,
        );
        let f_char = field.clone();
        let f_down = field.clone();
        let f_drag = field;

        outer
            .on_key_down(move |k| {
                if k.key == Key::Enter && !multiline {
                    return on_submit.as_ref().map(|f| f());
                }
                let mut nf = f_key.clone();
                let env = env_at(handler_size());
                let handled = with_text_font(font, |m| {
                    let h = apply_key(&mut nf, k, &env, m);
                    if h {
                        ensure_visible(&mut nf, &env, m);
                    }
                    h
                })
                .unwrap_or(false);
                handled.then(|| oc_key(nf))
            })
            .on_char(move |c| {
                if c.is_control() {
                    return None;
                }
                let mut nf = f_char.clone();
                nf.insert(c.encode_utf8(&mut [0; 4]));
                let env = env_at(handler_size());
                with_text_font(font, |m| ensure_visible(&mut nf, &env, m));
                Some(oc_char(nf))
            })
            .on_pointer_down(move |e| {
                let mut nf = f_down.clone();
                let env = env_at(e.size);
                with_text_font(font, |m| {
                    let idx = index_at_point(&nf, &env, e, m);
                    match e.click_count {
                        0 | 1 => nf.set_caret(idx, e.mods.shift),
                        2 => nf.select(nf.word_range(idx)),
                        _ => nf.select(nf.paragraph_range(idx)),
                    }
                    ensure_visible(&mut nf, &env, m);
                });
                Some(oc_down(nf))
            })
            .on_pointer_drag(move |e| {
                let mut nf = f_drag.clone();
                let env = env_at(e.size);
                with_text_font(font, |m| {
                    let idx = index_at_point(&nf, &env, e, m);
                    nf.set_caret(idx, true);
                    ensure_visible(&mut nf, &env, m);
                });
                (nf != f_drag).then(|| oc_drag(nf))
            })
    }
}

/// Split every laid-out line into runs of one color: `(text, x in px, color)`; `None` = the normal text color.
fn color_runs(
    text: &str,
    lay: &TextLayout,
    spans: &[(Range<usize>, Color)],
    size: f32,
    m: &mut dyn TextMeasure,
) -> Vec<Vec<(String, f32, Option<Color>)>> {
    // one color per byte would be simplest; spans are sorted instead and walked once per line
    let mut spans: Vec<(Range<usize>, Color)> = spans
        .iter()
        .filter(|(r, _)| r.start < r.end && r.end <= text.len())
        .cloned()
        .collect();
    spans.sort_by_key(|(r, _)| r.start);
    let mut out = Vec::with_capacity(lay.lines.len());
    let mut first = 0usize; // spans before this one end before the current line
    for (i, line) in lay.lines.iter().enumerate() {
        let (start, end) = (lay.starts[i], lay.starts[i] + lay.lines[i].len());
        while first < spans.len() && spans[first].0.end <= start {
            first += 1;
        }
        let mut runs: Vec<(String, f32, Option<Color>)> = Vec::new();
        let mut at = start;
        let mut push = |from: usize, to: usize, color: Option<Color>, m: &mut dyn TextMeasure| {
            if from < to && text.is_char_boundary(from) && text.is_char_boundary(to) {
                let x = m.caret_x(line, size, from - start);
                runs.push((text[from..to].to_string(), x, color));
            }
        };
        for (r, c) in &spans[first..] {
            if r.start >= end {
                break;
            }
            let (a, b) = (r.start.max(at), r.end.min(end));
            if a >= b {
                continue; // overlapped by an earlier span
            }
            push(at, a, None, m);
            push(a, b, Some(*c), m);
            at = b;
        }
        push(at, end, None, m);
        out.push(runs);
    }
    out
}

/// For each line, the x range of the selected part (None when the line has none).
fn selection_spans(
    f: &TextField,
    lay: &TextLayout,
    size: f32,
    m: &mut dyn TextMeasure,
) -> Vec<Option<(f32, f32)>> {
    let Some(sel) = f.selection() else {
        return vec![None; lay.lines.len()];
    };
    (0..lay.lines.len())
        .map(|i| {
            let start = lay.starts[i];
            let end = start + lay.lines[i].len();
            let (a, b) = (sel.start.max(start), sel.end.min(end));
            // an empty line inside the selection still shows a sliver
            let covers_break = sel.start <= end && sel.end > end;
            if a < b || (a == b && covers_break && sel.start < sel.end && sel.start <= start) {
                let x0 = m.caret_x(&lay.lines[i], size, a - start);
                let mut x1 = m.caret_x(&lay.lines[i], size, b - start);
                if covers_break {
                    x1 += 4.0; // the selected line break
                }
                Some((x0, x1))
            } else {
                None
            }
        })
        .collect()
}

// ------------------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;
    use gui_core::{Clipboard, Event, Modifiers, MouseButton, Point};
    use gui_ui::{App, Ui, ViewCx};
    use std::cell::RefCell;
    use std::time::Instant;

    /// 10 px per char, 20 px lines.
    struct Mono;
    impl TextMeasure for Mono {
        fn measure(&mut self, t: &str, _: f32) -> (f32, f32) {
            (t.chars().count() as f32 * 10.0, 20.0)
        }
    }

    struct Clip(Rc<RefCell<Option<String>>>);
    impl Clipboard for Clip {
        fn get(&self) -> Option<String> {
            self.0.borrow().clone()
        }
        fn set(&self, text: &str) {
            *self.0.borrow_mut() = Some(text.to_string());
        }
    }

    fn mods(shift: bool, ctrl: bool) -> Modifiers {
        Modifiers {
            shift,
            ctrl,
            alt: false,
        }
    }

    fn key(key: Key, shift: bool, ctrl: bool) -> KeyEvent {
        KeyEvent {
            key,
            mods: mods(shift, ctrl),
            repeat: false,
        }
    }

    fn env(multiline: bool, w: f32, h: f32) -> Env {
        Env {
            multiline,
            size: 14.0,
            boxed: (w, h),
            pad: (PAD_X, PAD_Y),
        }
    }

    /// Run `apply_key` with the Mono measurer; returns whether the key was handled.
    fn press(f: &mut TextField, k: KeyEvent, e: &Env) -> bool {
        apply_key(f, &k, e, &mut Mono)
    }

    #[test]
    fn color_runs_split_lines_at_span_edges() {
        let text = "ab cd\nef";
        let lay = env(true, 1000.0, 100.0).lay(&TextField::new(text), &mut Mono);
        let red = gui_core::rgb(0xff0000);
        let spans = [(3..5, red), (6..7, red)];
        let runs = color_runs(text, &lay, &spans, 14.0, &mut Mono);
        let line0: Vec<_> = runs[0].iter().map(|(s, x, c)| (s.as_str(), *x, c.is_some())).collect();
        assert_eq!(line0, [("ab ", 0.0, false), ("cd", 30.0, true)]);
        let line1: Vec<_> = runs[1].iter().map(|(s, x, c)| (s.as_str(), *x, c.is_some())).collect();
        assert_eq!(line1, [("e", 0.0, true), ("f", 10.0, false)]);
    }

    // ---- model

    #[test]
    fn typing_replaces_the_selection() {
        let mut f = TextField::new("hello world");
        f.select(0..5);
        f.insert("bye");
        assert_eq!(f.text(), "bye world");
        assert_eq!(f.caret(), 3);
        assert!(f.selection().is_none());
    }

    #[test]
    fn backspace_and_delete_by_char_and_word() {
        let mut f = TextField::new("one two  three");
        f.backspace(false);
        assert_eq!(f.text(), "one two  thre");
        f.backspace(true);
        assert_eq!(f.text(), "one two  ");
        f.backspace(true); // spaces, then the word
        assert_eq!(f.text(), "one ");
        let mut g = TextField::new("one two");
        g.set_caret(0, false);
        g.delete(true);
        assert_eq!(g.text(), "two");
        g.delete(false);
        assert_eq!(g.text(), "wo");
        // at the ends nothing happens
        g.delete(false);
        g.delete(false);
        g.delete(false);
        assert_eq!(g.text(), "");
    }

    #[test]
    fn multibyte_text_stays_on_boundaries() {
        let mut f = TextField::new("aé😀b");
        f.backspace(false);
        f.backspace(false);
        assert_eq!(f.text(), "aé");
        f.backspace(false);
        assert_eq!(f.text(), "a");
        let mut g = TextField::new("é");
        g.set_caret(1, false); // inside the 2-byte char: snaps back
        assert_eq!(g.caret(), 0);
    }

    #[test]
    fn word_moves() {
        let f = TextField::new("foo  bar, baz");
        assert_eq!(f.word_left(13), 10);
        assert_eq!(f.word_left(10), 8); // over the space, then the comma
        assert_eq!(f.word_left(8), 5);
        assert_eq!(f.word_left(5), 0);
        assert_eq!(f.word_right(0), 5);
        assert_eq!(f.word_right(5), 8);
        assert_eq!(f.word_right(8), 10);
        assert_eq!(f.word_right(10), 13);
        assert_eq!(f.word_right(13), 13);
        assert_eq!(f.word_range(6), 5..8);
        assert_eq!(f.word_range(3), 3..5); // the spaces
    }

    #[test]
    fn paragraph_range_stops_at_newlines() {
        let f = TextField::new("ab\ncd\nef");
        assert_eq!(f.paragraph_range(4), 3..5);
        assert_eq!(f.paragraph_range(0), 0..2);
        assert_eq!(f.paragraph_range(8), 6..8);
    }

    // ---- keys

    #[test]
    fn arrows_collapse_and_extend_selection() {
        let e = env(false, 200.0, 32.0);
        let mut f = TextField::new("hello");
        f.set_caret(2, false);
        assert!(press(&mut f, key(Key::Right, true, false), &e));
        assert!(press(&mut f, key(Key::Right, true, false), &e));
        assert_eq!(f.selected_text(), "ll");
        // plain Left collapses to the start of the selection
        assert!(press(&mut f, key(Key::Left, false, false), &e));
        assert_eq!((f.caret(), f.selection()), (2, None));
        assert!(press(&mut f, key(Key::End, true, false), &e));
        assert_eq!(f.selected_text(), "llo");
        assert!(press(&mut f, key(Key::Home, false, true), &e));
        assert_eq!(f.caret(), 0);
    }

    #[test]
    fn clipboard_shortcuts() {
        let store = Rc::new(RefCell::new(None));
        gui_core::set_clipboard(Box::new(Clip(store.clone())));
        let e = env(false, 200.0, 32.0);
        let mut f = TextField::new("hello world");
        f.select(0..5);
        assert!(press(&mut f, key(Key::Char('c'), false, true), &e));
        assert_eq!(store.borrow().as_deref(), Some("hello"));
        assert_eq!(f.text(), "hello world");
        assert!(press(&mut f, key(Key::Char('x'), false, true), &e));
        assert_eq!(f.text(), " world");
        f.set_caret(6, false);
        assert!(press(&mut f, key(Key::Char('v'), false, true), &e));
        assert_eq!(f.text(), " worldhello");
        // pasting multi-line text into an input flattens it; areas keep it
        *store.borrow_mut() = Some("a\r\nb\tc".into());
        let mut g = TextField::new("");
        press(&mut g, key(Key::Char('v'), false, true), &e);
        assert_eq!(g.text(), "a b c");
        let mut h = TextField::new("");
        press(
            &mut h,
            key(Key::Char('v'), false, true),
            &env(true, 200.0, 80.0),
        );
        assert_eq!(h.text(), "a\nb c");
        // select all
        assert!(press(&mut h, key(Key::Char('a'), false, true), &e));
        assert_eq!(h.selected_text(), "a\nb c");
    }

    #[test]
    fn unhandled_keys_bubble() {
        let e = env(false, 200.0, 32.0);
        let mut f = TextField::new("x");
        assert!(!press(&mut f, key(Key::Tab, false, false), &e));
        assert!(!press(&mut f, key(Key::Escape, false, false), &e));
        assert!(!press(&mut f, key(Key::Char('q'), false, true), &e)); // app shortcut
        assert!(!press(&mut f, key(Key::Char('a'), false, false), &e)); // typed via the char path
        assert!(!press(&mut f, key(Key::Enter, false, false), &e)); // input: not ours
        assert!(press(&mut f, key(Key::Up, false, false), &e)); // consumed, no page scroll
    }

    #[test]
    fn up_and_down_keep_the_column_over_short_lines() {
        let e = env(true, 200.0, 100.0);
        let mut f = TextField::new("abcdef\nab\nabcdef");
        f.set_caret(5, false); // column 5 on line 0
        assert!(press(&mut f, key(Key::Down, false, false), &e));
        assert_eq!(f.caret(), 9); // clamped to the end of "ab"
        assert!(press(&mut f, key(Key::Down, false, false), &e));
        assert_eq!(f.caret(), 15); // back to column 5
        assert!(press(&mut f, key(Key::Down, false, false), &e)); // past the end
        assert_eq!(f.caret(), 16);
        assert!(press(&mut f, key(Key::Up, true, false), &e));
        assert_eq!(f.selection(), Some(9..16)); // goal column 5 -> end of "ab"
        let mut g = TextField::new("ab\ncd");
        g.set_caret(1, false);
        press(&mut g, key(Key::Up, false, false), &e);
        assert_eq!(g.caret(), 0);
    }

    #[test]
    fn home_and_end_use_the_visual_line() {
        // inner width 100 - 16 = 84 px: 8 chars per line
        let e = env(true, 100.0, 100.0);
        let mut f = TextField::new("aaaa bbbb cccc");
        f.set_caret(12, false); // second line "bbbb cccc"? wraps as "aaaa" / "bbbb" / "cccc"
        let lay = e.lay(&f, &mut Mono);
        let (line, _) = lay.locate(12);
        assert!(line >= 1);
        press(&mut f, key(Key::Home, false, false), &e);
        assert_eq!(f.caret(), lay.starts[line]);
        press(&mut f, key(Key::End, false, false), &e);
        assert_eq!(f.caret(), lay.starts[line] + lay.lines[line].len());
    }

    #[test]
    fn enter_inserts_a_newline_in_areas() {
        let e = env(true, 200.0, 100.0);
        let mut f = TextField::new("ab");
        f.set_caret(1, false);
        assert!(press(&mut f, key(Key::Enter, false, false), &e));
        assert_eq!(f.text(), "a\nb");
        assert_eq!(f.caret(), 2);
    }

    #[test]
    fn caret_scrolls_into_view() {
        // inner width 100 - 16 = 84
        let e = env(false, 100.0, 32.0);
        let mut f = TextField::new("0123456789012345"); // 160 px
        ensure_visible(&mut f, &e, &mut Mono);
        assert!((f.scroll.0 - (160.0 + CARET_W - 84.0)).abs() < 0.01);
        f.set_caret(0, false);
        ensure_visible(&mut f, &e, &mut Mono);
        assert_eq!(f.scroll.0, 0.0);
        f.set_caret(12, false); // 120 px: needs scrolling right
        ensure_visible(&mut f, &e, &mut Mono);
        assert!((f.scroll.0 - (120.0 + CARET_W - 84.0)).abs() < 0.01);
        f.set_caret(11, false); // still inside: no change
        let before = f.scroll;
        ensure_visible(&mut f, &e, &mut Mono);
        assert_eq!(f.scroll, before);
    }

    #[test]
    fn area_scrolls_vertically_to_the_caret_line() {
        // inner height 56 - 12 = 44: two 20 px lines
        let e = env(true, 200.0, 56.0);
        let mut f = TextField::new("a\nb\nc\nd\ne");
        ensure_visible(&mut f, &e, &mut Mono);
        assert_eq!(f.scroll.1, 5.0 * 20.0 - 44.0);
        f.set_caret(0, false);
        ensure_visible(&mut f, &e, &mut Mono);
        assert_eq!(f.scroll.1, 0.0);
    }

    // ---- through the UI (events, focus, geometry)

    struct Form {
        name: TextField,
        bio: TextField,
        submits: u32,
    }

    #[derive(Clone)]
    enum Msg {
        Name(TextField),
        Bio(TextField),
        Submit,
    }

    impl App for Form {
        type Msg = Msg;
        fn update(&mut self, m: Msg) {
            match m {
                Msg::Name(f) => self.name = f,
                Msg::Bio(f) => self.bio = f,
                Msg::Submit => self.submits += 1,
            }
        }
        fn view(&self, _: &ViewCx) -> Element<Msg> {
            div()
                .size_full()
                .flex_col()
                .gap(2.0)
                .child(
                    text_input(&self.name, Msg::Name)
                        .placeholder("name")
                        .on_submit(Msg::Submit)
                        .width(200.0),
                )
                .child(text_area(&self.bio, Msg::Bio).width(200.0).rows(3))
        }
    }

    struct Ui2 {
        ui: Ui<Form>,
        t: Instant,
    }

    impl Ui2 {
        fn new() -> Self {
            let mut u = Ui2 {
                ui: Ui::new(Form {
                    name: TextField::new(""),
                    bio: TextField::new(""),
                    submits: 0,
                }),
                t: Instant::now(),
            };
            u.frame();
            u
        }

        fn frame(&mut self) {
            let t = self.t;
            self.ui.paint(400.0, 300.0, &mut Mono, t);
        }

        fn send(&mut self, e: Event) {
            gui_core::scope_text_measure(&mut Mono, || self.ui.event(e));
            self.frame();
        }

        fn click(&mut self, x: f32, y: f32) {
            let pos = Point { x, y };
            let m = Modifiers::default();
            self.send(Event::MouseMove(pos));
            self.send(Event::MouseDown {
                pos,
                button: MouseButton::Left,
                mods: m,
            });
            self.send(Event::MouseUp {
                pos,
                button: MouseButton::Left,
                mods: m,
            });
        }

        fn type_str(&mut self, s: &str) {
            for c in s.chars() {
                self.send(Event::Char(c));
            }
        }

        fn key(&mut self, k: Key, shift: bool, ctrl: bool) {
            self.send(Event::KeyDown(key(k, shift, ctrl)));
        }
    }

    #[test]
    fn click_focuses_then_typing_edits_the_field() {
        let mut u = Ui2::new();
        u.click(50.0, 15.0); // inside the input (top 0..32)
        u.type_str("hi you");
        assert_eq!(u.ui.app.name.text(), "hi you");
        u.key(Key::Backspace, false, false);
        u.key(Key::Left, false, false);
        u.key(Key::Left, true, false);
        assert_eq!(u.ui.app.name.selected_text(), "y");
        u.type_str("Y");
        assert_eq!(u.ui.app.name.text(), "hi Yo");
    }

    #[test]
    fn enter_submits_and_does_not_edit_inputs() {
        let mut u = Ui2::new();
        u.click(50.0, 15.0);
        u.type_str("x");
        u.key(Key::Enter, false, false);
        assert_eq!(u.ui.app.submits, 1);
        assert_eq!(u.ui.app.name.text(), "x");
    }

    #[test]
    fn clicking_places_the_caret_by_x() {
        let mut u = Ui2::new();
        u.ui.app.name = TextField::new("abcdef");
        u.ui.invalidate();
        u.frame();
        u.click(8.0 + 24.0, 15.0); // 24 px into the text: nearer the boundary at 20
        assert_eq!(u.ui.app.name.caret(), 2);
        u.click(190.0, 15.0); // far right inside the box: past the end of the text
        assert_eq!(u.ui.app.name.caret(), 6);
    }

    #[test]
    fn dragging_selects_and_double_click_picks_a_word() {
        let mut u = Ui2::new();
        u.ui.app.name = TextField::new("foo bar baz");
        u.ui.invalidate();
        u.frame();
        let m = Modifiers::default();
        let down = Point {
            x: 8.0 + 4.0,
            y: 15.0,
        };
        u.send(Event::MouseMove(down));
        u.send(Event::MouseDown {
            pos: down,
            button: MouseButton::Left,
            mods: m,
        });
        u.send(Event::MouseMove(Point {
            x: 8.0 + 62.0,
            y: 15.0,
        }));
        u.send(Event::MouseUp {
            pos: Point {
                x: 8.0 + 62.0,
                y: 15.0,
            },
            button: MouseButton::Left,
            mods: m,
        });
        assert_eq!(u.ui.app.name.selected_text(), "foo ba");
        // double click on "bar"
        let at = Point {
            x: 8.0 + 55.0,
            y: 15.0,
        };
        for _ in 0..2 {
            u.send(Event::MouseDown {
                pos: at,
                button: MouseButton::Left,
                mods: m,
            });
            u.send(Event::MouseUp {
                pos: at,
                button: MouseButton::Left,
                mods: m,
            });
        }
        assert_eq!(u.ui.app.name.selected_text(), "bar");
    }

    #[test]
    fn the_area_wraps_edits_and_moves_between_lines() {
        let mut u = Ui2::new();
        u.click(50.0, 32.0 + 6.0 + 10.0 + 8.0); // inside the area (below the 32 px input + gap)
        u.type_str("aaaa bbbb cccc"); // wraps at 184 px? 18 chars fit, so one line
        assert_eq!(u.ui.app.bio.text(), "aaaa bbbb cccc");
        u.key(Key::Enter, false, false);
        u.type_str("dd");
        assert_eq!(u.ui.app.bio.text(), "aaaa bbbb cccc\ndd");
        u.key(Key::Up, false, false);
        assert_eq!(u.ui.app.bio.caret(), 2);
        u.key(Key::End, false, false);
        assert_eq!(u.ui.app.bio.caret(), 14);
    }

    #[test]
    fn the_cursor_over_a_field_is_the_text_beam() {
        let mut u = Ui2::new();
        u.send(Event::MouseMove(Point { x: 50.0, y: 15.0 }));
        assert_eq!(u.ui.cursor(), CursorIcon::Text);
        u.send(Event::MouseMove(Point { x: 350.0, y: 250.0 }));
        assert_eq!(u.ui.cursor(), CursorIcon::Arrow);
    }

    #[test]
    fn placeholder_shows_only_while_empty() {
        let mut u = Ui2::new();
        let has = |u: &mut Ui2, s: &str| {
            let t = u.t;
            let f = u.ui.paint(400.0, 300.0, &mut Mono, t);
            f.cmds
                .iter()
                .any(|c| matches!(c, gui_core::DrawCmd::Text { text, .. } if text == s))
        };
        assert!(has(&mut u, "name"));
        u.click(50.0, 15.0);
        u.type_str("a");
        assert!(!has(&mut u, "name"));
        assert!(has(&mut u, "a"));
    }
}
