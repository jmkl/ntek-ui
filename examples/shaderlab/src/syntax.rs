//! A small WGSL tokenizer for highlighting, and the word list for completion.
//!
//! Both are plain data + functions: nothing here knows about the GUI, so they are easy to test and to reuse.

use std::ops::Range;

use gui::prelude::Color;

/// What a word is; decides its color in the editor and its tag in the completion list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Keyword,
    Type,
    Builtin,
    /// something this library provides: `u.*`, `scene`, `effect`, the Shadertoy names
    Api,
    /// a member of the `u` uniform block (offered after `u.`)
    Member,
}

/// One completion candidate.
pub struct Item {
    pub name: &'static str,
    /// what replaces the typed prefix (a function gets its `(`)
    pub insert: &'static str,
    pub kind: Kind,
    pub doc: &'static str,
}

const fn it(name: &'static str, insert: &'static str, kind: Kind, doc: &'static str) -> Item {
    Item { name, insert, kind, doc }
}

use Kind::*;

pub const ITEMS: &[Item] = &[
    // ---- this library
    it("u", "u.", Api, "the uniform block: u.time, u.mouse, ..."),
    it("scene", "scene(", Api, "scene(uv) -> vec4: the frame drawn so far"),
    it("effect", "effect", Api, "fn effect(uv: vec2<f32>, px: vec2<f32>) -> vec4<f32>"),
    it("mainImage", "mainImage", Api, "Shadertoy entry: fn mainImage(fragColor: ptr<function, vec4<f32>>, fragCoord: vec2<f32>)"),
    it("iResolution", "iResolution", Api, "Shadertoy: window size (vec3, .xy)"),
    it("iTime", "iTime", Api, "Shadertoy: seconds since the effect started"),
    it("iTimeDelta", "iTimeDelta", Api, "Shadertoy: seconds since the last frame"),
    it("iFrame", "iFrame", Api, "Shadertoy: frame counter (i32)"),
    it("iMouse", "iMouse", Api, "Shadertoy: .xy pointer, .zw pointer while pressed"),
    it("iChannel0", "iChannel0", Api, "Shadertoy: the frame drawn so far (texture)"),
    it("iChannel0_sampler", "iChannel0_sampler", Api, "Shadertoy: sampler of iChannel0"),
    // ---- u.*
    it("resolution", "resolution", Member, "vec2: window size, device px"),
    it("mouse", "mouse", Member, "vec2: pointer, device px (far off-screen outside the window)"),
    it("pressed", "pressed", Member, "f32: 1.0 while a button is down"),
    it("time", "time", Member, "f32: seconds since the renderer started"),
    it("t", "t", Member, "f32: seconds since this effect started"),
    it("progress", "progress", Member, "f32: 0..1 over a timed effect"),
    it("dt", "dt", Member, "f32: seconds since the last frame"),
    it("frame", "frame", Member, "u32: frame counter"),
    it("scale", "scale", Member, "f32: device px per logical px"),
    it("region", "region", Member, "vec4: x, y, w, h of the effect's rectangle, device px"),
    it("params", "params", Member, "vec4: Effect::params (the sliders here)"),
    it("color", "color", Member, "vec4: Effect::color"),
    // ---- keywords
    it("fn", "fn ", Keyword, "function"),
    it("let", "let ", Keyword, "immutable binding"),
    it("var", "var ", Keyword, "mutable variable"),
    it("const", "const ", Keyword, "constant"),
    it("struct", "struct ", Keyword, "structure"),
    it("return", "return ", Keyword, ""),
    it("if", "if ", Keyword, ""),
    it("else", "else ", Keyword, ""),
    it("for", "for ", Keyword, "for (var i = 0; i < n; i++) { }"),
    it("while", "while ", Keyword, ""),
    it("loop", "loop ", Keyword, ""),
    it("break", "break", Keyword, ""),
    it("continue", "continue", Keyword, ""),
    it("discard", "discard", Keyword, ""),
    it("switch", "switch ", Keyword, ""),
    it("case", "case ", Keyword, ""),
    it("default", "default", Keyword, ""),
    it("true", "true", Keyword, ""),
    it("false", "false", Keyword, ""),
    // ---- types
    it("f32", "f32", Type, "32-bit float"),
    it("i32", "i32", Type, "32-bit signed integer"),
    it("u32", "u32", Type, "32-bit unsigned integer"),
    it("bool", "bool", Type, ""),
    it("vec2", "vec2<f32>(", Type, "vec2<f32>(x, y)"),
    it("vec3", "vec3<f32>(", Type, "vec3<f32>(x, y, z)"),
    it("vec4", "vec4<f32>(", Type, "vec4<f32>(x, y, z, w)"),
    it("mat2x2", "mat2x2<f32>(", Type, ""),
    it("mat3x3", "mat3x3<f32>(", Type, ""),
    it("mat4x4", "mat4x4<f32>(", Type, ""),
    it("array", "array<", Type, ""),
    it("ptr", "ptr<function, ", Type, ""),
    // ---- builtins
    it("abs", "abs(", Builtin, "abs(x)"),
    it("acos", "acos(", Builtin, ""),
    it("asin", "asin(", Builtin, ""),
    it("atan", "atan(", Builtin, ""),
    it("atan2", "atan2(", Builtin, "atan2(y, x)"),
    it("ceil", "ceil(", Builtin, ""),
    it("clamp", "clamp(", Builtin, "clamp(x, lo, hi)"),
    it("cos", "cos(", Builtin, ""),
    it("cross", "cross(", Builtin, ""),
    it("distance", "distance(", Builtin, "distance(a, b)"),
    it("dot", "dot(", Builtin, ""),
    it("exp", "exp(", Builtin, ""),
    it("floor", "floor(", Builtin, ""),
    it("fract", "fract(", Builtin, "x - floor(x)"),
    it("length", "length(", Builtin, ""),
    it("log", "log(", Builtin, ""),
    it("max", "max(", Builtin, ""),
    it("min", "min(", Builtin, ""),
    it("mix", "mix(", Builtin, "mix(a, b, t)"),
    it("normalize", "normalize(", Builtin, ""),
    it("pow", "pow(", Builtin, "pow(x, y)"),
    it("reflect", "reflect(", Builtin, ""),
    it("round", "round(", Builtin, ""),
    it("select", "select(", Builtin, "select(if_false, if_true, cond)"),
    it("sign", "sign(", Builtin, ""),
    it("sin", "sin(", Builtin, ""),
    it("smoothstep", "smoothstep(", Builtin, "smoothstep(edge0, edge1, x)"),
    it("sqrt", "sqrt(", Builtin, ""),
    it("step", "step(", Builtin, "step(edge, x)"),
    it("tan", "tan(", Builtin, ""),
    it("textureSample", "textureSample(", Builtin, "not in effects: use scene(uv) or textureSampleLevel"),
    it("textureSampleLevel", "textureSampleLevel(", Builtin, "textureSampleLevel(tex, sampler, uv, 0.0)"),
    it("textureDimensions", "textureDimensions(", Builtin, ""),
];

/// Colors by kind; picked once per view from the theme's lightness.
#[derive(Clone, Copy)]
pub struct Palette {
    pub keyword: Color,
    pub ty: Color,
    pub builtin: Color,
    pub api: Color,
    pub func: Color,
    pub number: Color,
    pub comment: Color,
    pub attr: Color,
}

impl Palette {
    pub fn new(dark: bool) -> Palette {
        let c = Color::hex;
        if dark {
            Palette {
                keyword: c(0xc792ea),
                ty: c(0xffcb6b),
                builtin: c(0x82aaff),
                api: c(0x4fd6be),
                func: c(0x89b4fa),
                number: c(0xf78c6c),
                comment: c(0x7a8294),
                attr: c(0xff757f),
            }
        } else {
            Palette {
                keyword: c(0x8250c8),
                ty: c(0xa06a00),
                builtin: c(0x2859c9),
                api: c(0x007a68),
                func: c(0x2f63b5),
                number: c(0xc2501f),
                comment: c(0x80858f),
                attr: c(0xc0304a),
            }
        }
    }

    pub fn of(&self, k: Kind) -> Color {
        match k {
            Keyword => self.keyword,
            Type => self.ty,
            Builtin => self.builtin,
            Api | Member => self.api,
        }
    }
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn kind_of(word: &str, member_of_u: bool) -> Option<Kind> {
    if member_of_u {
        return ITEMS.iter().find(|i| i.kind == Member && i.name == word).map(|i| i.kind);
    }
    if word.len() > 4 && (word.starts_with("vec") || word.starts_with("mat")) && word.contains('x') {
        return Some(Type);
    }
    // `vec3f`, `mat4x4f` aliases
    if (word.starts_with("vec") || word.starts_with("mat")) && word.ends_with(['f', 'i', 'u', 'h']) && word.len() <= 8 {
        return Some(Type);
    }
    ITEMS.iter().find(|i| i.kind != Member && i.name == word).map(|i| i.kind)
}

/// Color ranges for `src`: comments, numbers, attributes, keywords, types, built-in functions, this
/// library's names and called user functions. Anything not returned keeps the normal text color.
pub fn highlight(src: &str, pal: &Palette) -> Vec<(Range<usize>, Color)> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut prev_word = String::new(); // the last identifier, to know what follows `u.`
    let mut prev_dot_after_u = false;
    while i < b.len() {
        let c = b[i] as char;
        if c == '/' && b.get(i + 1) == Some(&b'/') {
            let end = src[i..].find('\n').map_or(src.len(), |n| i + n);
            out.push((i..end, pal.comment));
            i = end;
        } else if c == '/' && b.get(i + 1) == Some(&b'*') {
            let end = src[i + 2..].find("*/").map_or(src.len(), |n| i + 2 + n + 2);
            out.push((i..end, pal.comment));
            i = end;
        } else if c == '@' {
            let mut j = i + 1;
            while j < b.len() && is_ident(b[j] as char) {
                j += 1;
            }
            out.push((i..j, pal.attr));
            i = j;
        } else if c.is_ascii_digit() || (c == '.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let mut j = i + 1;
            while j < b.len() && ((b[j] as char).is_ascii_alphanumeric() || b[j] == b'.') {
                j += 1;
            }
            out.push((i..j, pal.number));
            i = j;
            prev_word.clear();
            prev_dot_after_u = false;
        } else if is_ident_start(c) {
            let mut j = i + 1;
            while j < b.len() && is_ident(b[j] as char) {
                j += 1;
            }
            let word = &src[i..j];
            let color = match kind_of(word, prev_dot_after_u) {
                Some(k) => Some(pal.of(k)),
                None => {
                    // a call of one of the user's own functions
                    let next = src[j..].trim_start_matches([' ', '\t']);
                    next.starts_with('(').then_some(pal.func)
                }
            };
            if let Some(color) = color {
                out.push((i..j, color));
            }
            prev_dot_after_u = false;
            prev_word = word.to_string();
            i = j;
        } else {
            // `u.` opens a member lookup
            prev_dot_after_u = c == '.' && prev_word == "u" && i > 0 && b[i - 1] == b'u';
            if !c.is_whitespace() && c != '.' {
                prev_word.clear();
            }
            i += c.len_utf8();
        }
    }
    out
}

/// The word being typed at `caret`: its byte range, and whether it follows `u.`.
pub fn word_at(src: &str, caret: usize) -> Option<(Range<usize>, bool)> {
    if caret > src.len() || !src.is_char_boundary(caret) {
        return None;
    }
    let before = &src[..caret];
    let start = before
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_ident(*c))
        .last()
        .map_or(caret, |(i, _)| i);
    let after_u = before[..start].strip_suffix('.').is_some_and(|h| {
        h.ends_with('u') && !h[..h.len() - 1].ends_with(is_ident)
    });
    Some((start..caret, after_u))
}

/// Candidates for the word at `caret`, best first (at most `max`). Empty when nothing is being typed.
pub fn complete(src: &str, caret: usize, max: usize) -> (Range<usize>, Vec<&'static Item>) {
    let Some((range, member)) = word_at(src, caret) else {
        return (caret..caret, Vec::new());
    };
    let prefix = src[range.clone()].to_ascii_lowercase();
    if prefix.is_empty() && !member {
        return (range, Vec::new());
    }
    // starting with a digit means a number, not a word
    if src[range.clone()].starts_with(|c: char| c.is_ascii_digit()) {
        return (range, Vec::new());
    }
    let mut hits: Vec<&'static Item> = ITEMS
        .iter()
        .filter(|i| (i.kind == Member) == member)
        .filter(|i| i.name.to_ascii_lowercase().starts_with(&prefix))
        // typing it out in full is done: no need to offer the same word again
        .filter(|i| !(i.name.len() == prefix.len() && i.insert == i.name))
        .collect();
    // this library's names first, then shorter words
    hits.sort_by_key(|i| (i.kind != Api && i.kind != Member, i.name.len()));
    hits.truncate(max);
    (range, hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<(&str, Color)> {
        let pal = Palette::new(true);
        highlight(src, &pal).into_iter().map(|(r, c)| (&src[r], c)).collect()
    }

    #[test]
    fn colors_keywords_numbers_comments_and_the_api() {
        let pal = Palette::new(true);
        let got = kinds("fn effect(uv: vec2<f32>) { let a = 1.5; // hi\n u.time }");
        let has = |s: &str, c: Color| got.iter().any(|(t, col)| *t == s && *col == c);
        assert!(has("fn", pal.keyword));
        assert!(has("effect", pal.api));
        assert!(has("vec2", pal.ty));
        assert!(has("1.5", pal.number));
        assert!(has("// hi", pal.comment));
        assert!(has("u", pal.api));
        assert!(has("time", pal.api));
    }

    #[test]
    fn a_member_is_only_colored_after_u() {
        let got = kinds("let time = 1.0; v.time; u.time");
        assert_eq!(got.iter().filter(|(t, _)| *t == "time").count(), 1);
    }

    #[test]
    fn user_function_calls_are_colored() {
        let pal = Palette::new(true);
        let got = kinds("fn noise(p: vec2<f32>) -> f32 { return 0.0; }\nlet x = noise (uv);");
        assert!(got.iter().any(|(t, c)| *t == "noise" && *c == pal.func));
    }

    #[test]
    fn block_comments_may_be_unterminated() {
        let src = "let a = 1; /* open";
        assert!(highlight(src, &Palette::new(false)).iter().any(|(r, _)| &src[r.clone()] == "/* open"));
    }

    #[test]
    fn completes_prefixes_and_members() {
        let (r, hits) = complete("let x = smo", 11, 8);
        assert_eq!(r, 8..11);
        assert_eq!(hits[0].name, "smoothstep");
        let src = "u.";
        let (r, hits) = complete(src, 2, 20);
        assert_eq!(r, 2..2);
        assert!(hits.iter().any(|i| i.name == "mouse"));
        assert!(hits.iter().all(|i| i.kind == Kind::Member));
        let (_, hits) = complete("u.prog", 6, 8);
        let names: Vec<_> = hits.iter().map(|i| i.name).collect();
        assert_eq!(names, ["progress"]);
    }

    #[test]
    fn nothing_is_offered_for_numbers_or_empty_words() {
        assert!(complete("let a = 12", 10, 8).1.is_empty());
        assert!(complete("let a = ", 8, 8).1.is_empty());
        assert!(complete("", 0, 8).1.is_empty());
    }

    #[test]
    fn library_words_come_first() {
        let (_, hits) = complete("s", 1, 8);
        assert_eq!(hits[0].name, "scene");
    }

    #[test]
    fn a_complete_plain_word_is_not_offered_again() {
        // `sin` completes to `sin(`, so it is still offered; `f32` is finished
        assert!(complete("f32", 3, 8).1.iter().all(|i| i.name != "f32"));
        assert!(complete("sin", 3, 8).1.iter().any(|i| i.name == "sin"));
    }
}
