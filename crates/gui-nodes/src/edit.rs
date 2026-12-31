//! Text editing for text fields: the string operations (pure, so they are testable) and the
//! state of the edit in progress.

use crate::graph::{Graph, NodeId};

/// A number the canvas can edit: a socket's value bar or a number field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NumRef {
    /// input socket `index` of `node`
    Socket(NodeId, u16),
    /// field `index` of `node`
    Field(NodeId, u16),
}

/// One step of the edit's own undo history: the text and the caret.
pub(crate) type Step = (String, usize);

/// The edit in progress.
pub(crate) struct Edit {
    pub node: NodeId,
    /// the field being edited (or the socket, for a number typed into a value bar)
    pub field: u16,
    /// set when a number is being typed: the text lives in `buf`, not in the graph
    pub num: Option<NumRef>,
    /// the text of a number being typed
    pub buf: String,
    /// earlier states of the text, for Ctrl+Z
    pub hist: Vec<Step>,
    /// undone states, for Ctrl+Y
    pub redo: Vec<Step>,
    /// the kind of the last edit, so a run of typing is one undo step (0: never merges)
    pub last: u8,
    /// caret as a char index into the text
    pub cursor: usize,
    /// the text when the edit began (Esc puts it back)
    pub before: String,
    /// the graph when the edit began: the undo step if the text changed
    pub snap: Graph,
    /// caret x relative to the line start, and its line, at the base font size
    pub caret: (f32, usize),
    /// how far the text is scrolled to keep the caret visible (x, y), graph units
    pub scroll: (f32, f32),
    /// the other end of the selection (the caret is one end)
    pub anchor: Option<usize>,
    /// the selection as (line, x0, x1) spans, for painting; x relative to the line start
    pub sel: Vec<(usize, f32, f32)>,
}

impl Edit {
    /// The selected range (start, end) in chars, if any.
    pub fn range(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        (a != self.cursor).then(|| (a.min(self.cursor), a.max(self.cursor)))
    }

    /// Remember the state before an edit of `kind` so Ctrl+Z can restore it. Edits of the same
    /// non-zero kind in a row (typing a word, holding Backspace) share one step.
    pub fn remember(&mut self, text: &str, cursor: usize, kind: u8) {
        if kind == 0 || kind != self.last || self.hist.is_empty() {
            self.hist.push((text.to_string(), cursor));
            if self.hist.len() > 200 {
                self.hist.remove(0);
            }
        }
        self.last = kind;
        self.redo.clear();
    }

    /// Step back: the previous text and caret, given the current ones.
    pub fn undo(&mut self, text: &str, cursor: usize) -> Option<Step> {
        let prev = self.hist.pop()?;
        self.redo.push((text.to_string(), cursor));
        self.last = 0;
        Some(prev)
    }

    /// Step forward again after an undo.
    pub fn redo(&mut self, text: &str, cursor: usize) -> Option<Step> {
        let next = self.redo.pop()?;
        self.hist.push((text.to_string(), cursor));
        self.last = 0;
        Some(next)
    }
}

/// The chars `a..b` of `s`.
pub(crate) fn slice(s: &str, a: usize, b: usize) -> String {
    s.chars().skip(a).take(b.saturating_sub(a)).collect()
}

/// Delete the chars `a..b`.
pub(crate) fn delete_range(s: &mut String, a: usize, b: usize) {
    let (x, y) = (byte(s, a), byte(s, b));
    s.replace_range(x..y, "");
}

/// The word (run of letters and digits, or of other non-space chars) around char index `i`.
pub(crate) fn word_at(s: &str, i: usize) -> (usize, usize) {
    let cs: Vec<char> = s.chars().collect();
    if cs.is_empty() {
        return (0, 0);
    }
    let i = i.min(cs.len() - 1);
    let class = |c: char| {
        if c.is_alphanumeric() || c == '_' {
            0
        } else if c.is_whitespace() {
            1
        } else {
            2
        }
    };
    let k = class(cs[i]);
    let (mut a, mut b) = (i, i + 1);
    while a > 0 && class(cs[a - 1]) == k {
        a -= 1;
    }
    while b < cs.len() && class(cs[b]) == k {
        b += 1;
    }
    (a, b)
}

fn byte(s: &str, chars: usize) -> usize {
    s.char_indices().nth(chars).map_or(s.len(), |(i, _)| i)
}

/// Number of chars.
pub(crate) fn len(s: &str) -> usize {
    s.chars().count()
}

/// Insert `c` at the caret.
pub(crate) fn insert(s: &mut String, cur: &mut usize, c: char) {
    s.insert(byte(s, *cur), c);
    *cur += 1;
}

/// Insert a string at the caret.
pub(crate) fn insert_str(s: &mut String, cur: &mut usize, t: &str) {
    s.insert_str(byte(s, *cur), t);
    *cur += len(t);
}

/// Delete the char before the caret.
pub(crate) fn backspace(s: &mut String, cur: &mut usize) -> bool {
    if *cur == 0 {
        return false;
    }
    *cur -= 1;
    s.remove(byte(s, *cur));
    true
}

/// Delete the char after the caret.
pub(crate) fn delete(s: &mut String, cur: usize) -> bool {
    if cur >= len(s) {
        return false;
    }
    s.remove(byte(s, cur));
    true
}

/// (line, column) of a char index.
pub(crate) fn line_col(s: &str, cur: usize) -> (usize, usize) {
    let mut line = 0;
    let mut col = 0;
    for (i, c) in s.chars().enumerate() {
        if i == cur {
            return (line, col);
        }
        if c == '\n' {
            line += 1;
            col = 0;
        } else {
            col += 1;
        }
    }
    (line, col)
}

/// Char index of (line, column), the column clamped to the line's length.
pub(crate) fn index_of(s: &str, line: usize, col: usize) -> usize {
    let mut idx = 0;
    for (l, text) in s.split('\n').enumerate() {
        let n = len(text);
        if l == line {
            return idx + col.min(n);
        }
        idx += n + 1;
    }
    len(s)
}

/// Caret one line up or down, keeping the column where it can.
pub(crate) fn vertical(s: &str, cur: usize, down: bool) -> usize {
    let (l, c) = line_col(s, cur);
    let lines = s.split('\n').count();
    if down {
        if l + 1 >= lines {
            return len(s);
        }
        index_of(s, l + 1, c)
    } else {
        if l == 0 {
            return 0;
        }
        index_of(s, l - 1, c)
    }
}

/// Start of the caret's line.
pub(crate) fn line_start(s: &str, cur: usize) -> usize {
    index_of(s, line_col(s, cur).0, 0)
}

/// End of the caret's line.
pub(crate) fn line_end(s: &str, cur: usize) -> usize {
    index_of(s, line_col(s, cur).0, usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_and_delete_by_char_not_byte() {
        let mut s = String::from("héllo");
        let mut c = 2;
        insert(&mut s, &mut c, 'X');
        assert_eq!(s, "héXllo");
        assert_eq!(c, 3);
        assert!(backspace(&mut s, &mut c));
        assert_eq!(s, "héllo");
        assert!(delete(&mut s, 1));
        assert_eq!(s, "hllo");
        let mut z = 0;
        assert!(!backspace(&mut s, &mut z));
    }

    #[test]
    fn lines_and_columns() {
        let s = "ab\ncde\n\nf";
        assert_eq!(line_col(s, 0), (0, 0));
        assert_eq!(line_col(s, 4), (1, 1));
        assert_eq!(line_col(s, 7), (2, 0));
        assert_eq!(index_of(s, 1, 99), 6);
        assert_eq!(vertical(s, 4, true), 7);
        assert_eq!(vertical(s, 4, false), 1);
        assert_eq!(line_start(s, 5), 3);
        assert_eq!(line_end(s, 3), 6);
    }

    #[test]
    fn ranges_slices_and_words() {
        let mut s = String::from("héllo wörld");
        assert_eq!(slice(&s, 1, 4), "éll");
        assert_eq!(word_at(&s, 8), (6, 11));
        assert_eq!(word_at(&s, 5), (5, 6));
        delete_range(&mut s, 0, 6);
        assert_eq!(s, "wörld");
    }

    fn blank() -> Edit {
        Edit {
            node: NodeId(1),
            field: 0,
            num: None,
            buf: String::new(),
            hist: Vec::new(),
            redo: Vec::new(),
            last: 0,
            cursor: 0,
            before: String::new(),
            snap: Graph::new(),
            caret: (0.0, 0),
            scroll: (0.0, 0.0),
            anchor: None,
            sel: Vec::new(),
        }
    }

    #[test]
    fn typing_merges_into_one_undo_step_and_redo_replays_it() {
        let mut e = blank();
        e.remember("", 0, 1);
        e.remember("a", 1, 1);
        e.remember("ab", 2, 1);
        assert_eq!(e.hist.len(), 1);
        e.remember("abc", 3, 0);
        assert_eq!(e.hist.len(), 2);
        assert_eq!(e.undo("abcd", 4), Some(("abc".to_string(), 3)));
        assert_eq!(e.undo("abc", 3), Some((String::new(), 0)));
        assert_eq!(e.undo("", 0), None);
        assert_eq!(e.redo("", 0), Some(("abc".to_string(), 3)));
        // a new edit forgets what could have been redone
        e.remember("abc", 3, 1);
        assert!(e.redo.is_empty());
    }

    #[test]
    fn paste_inserts_at_the_caret() {
        let mut s = String::from("ac");
        let mut c = 1;
        insert_str(&mut s, &mut c, "bé");
        assert_eq!(s, "abéc");
        assert_eq!(c, 3);
    }
}
