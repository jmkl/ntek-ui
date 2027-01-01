//! Built-in syntax highlighting for `text_input` / `text_area` (`Built::highlight`).
//!
//! [`Palette`] picks the colors, [`Lang`] the language; the result is a closure with the
//! `Highlighter` shape (`.highlight(..)` takes any `Fn(&str) -> Vec<(Range<usize>, Color)>`):
//!
//! ```ignore
//! use gui::widgets::highlight::{Lang, Palette};
//!
//! text_area(&self.code, Msg::Code)
//!     .font_family("Consolas")                       // monospace: colors line up with the caret
//!     .highlight(Palette::from_theme().highlighter(Lang::Wgsl))
//! ```
//!
//! Languages: [`Lang::Wgsl`], [`Lang::Json`], [`Lang::JavaScript`], plus [`Palette::keywords`]
//! for anything else (give it a word list; comments, strings and numbers are colored like
//! everywhere).
//!
//! These are small single-pass tokenizers, not parsers: they color keywords, types, built-ins,
//! function calls, numbers, strings, comments, attributes and (in JSON) property keys. They run
//! on every view of the field, so they are linear in the text. Known limits: template-literal
//! `${..}` interpolations in JS are colored as part of the string, regex literals are not
//! recognized (a `/` after code starts a comment), and WGSL block comments nest while JS and
//! JSON ones do not.

use std::ops::Range;

use gui_core::Color;

/// Colors by token kind. [`Palette::dark()`] / [`Palette::light()`] are built in;
/// [`Palette::from_theme()`] follows the current theme's light/dark flag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// `fn`, `let`, `const`, `if`, ...
    pub keyword: Color,
    /// types: `vec4<f32>`, `string`, a name after `class`
    pub ty: Color,
    /// built-in functions (`sin`, `Math.max`) and calls of your own functions
    pub func: Color,
    /// number literals
    pub number: Color,
    /// string literals
    pub string: Color,
    /// comments
    pub comment: Color,
    /// WGSL attributes (`@binding`), JS/TS decorators
    pub attr: Color,
    /// JSON property keys
    pub property: Color,
}

impl Palette {
    /// Catppuccin-Mocha-flavored colors for dark UIs.
    pub fn dark() -> Palette {
        let c = Color::hex;
        Palette {
            keyword: c(0xc792ea),
            ty: c(0xffcb6b),
            func: c(0x89b4fa),
            number: c(0xf78c6c),
            string: c(0xa6e3a1),
            comment: c(0x7a8294),
            attr: c(0xff757f),
            property: c(0x74c7ec),
        }
    }

    /// GitHub-light-flavored colors for light UIs.
    pub fn light() -> Palette {
        let c = Color::hex;
        Palette {
            keyword: c(0x8250c8),
            ty: c(0xa06a00),
            func: c(0x2f63b5),
            number: c(0xc2501f),
            string: c(0x0a3069),
            comment: c(0x80858f),
            attr: c(0xc0304a),
            property: c(0x0550ae),
        }
    }

    /// The dark or light palette, following the current theme's `dark` flag
    /// (`crate::theme::current_def().dark`). A snapshot: call it inside the `highlight`
    /// closure to follow `theme::apply(..)` at runtime.
    pub fn from_theme() -> Palette {
        if crate::theme::current_def().dark {
            Palette::dark()
        } else {
            Palette::light()
        }
    }

    /// A highlighter closure for `.highlight(..)`: [`highlight`] with this palette and `lang`.
    pub fn highlighter(self, lang: Lang) -> impl Fn(&str) -> Vec<(Range<usize>, Color)> + 'static {
        move |src: &str| highlight(src, lang, &self)
    }

    /// A general-purpose highlighter for anything that is not one of the [`Lang`]s: words from
    /// `keywords` get [`Palette::keyword`], plus the usual comments (`//`, `/* .. */`), strings
    /// (`'..'`, `".."`) and numbers. Good enough for config files, DSLs, SQL-ish text.
    pub fn keywords(
        self,
        keywords: &[&str],
    ) -> impl Fn(&str) -> Vec<(Range<usize>, Color)> + 'static {
        let words: Vec<String> = keywords.iter().map(|w| w.to_string()).collect();
        move |src: &str| highlight_keywords(src, &words, &self)
    }
}

impl Default for Palette {
    fn default() -> Palette {
        Palette::dark()
    }
}

/// Which language [`highlight`] should tokenize.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    /// WGSL: keywords, types (`vec4<f32>` and friends), built-in functions, `@attributes`,
    /// calls of the shader's own functions, comments (block comments nest), numbers.
    Wgsl,
    /// JSON: property keys, string values, numbers, `true` / `false` / `null`. `//` and
    /// `/* .. */` are tolerated (JSONC) and colored as comments.
    Json,
    /// JavaScript (and TypeScript-ish): keywords, TS primitive types, global objects, calls of
    /// functions, names after `class` / `interface` / `enum` / `type`, decorators, strings
    /// (including template literals), comments, numbers (hex, exponent, `_` separators).
    JavaScript,
}

/// Color ranges for `src` in `lang` with `pal`: `(byte range, color)` pairs, in any order;
/// anything not listed keeps the field's normal text color. Ranges always fall on `char`
/// boundaries. This is what the closures from [`Palette::highlighter`] and [`Palette::keywords`]
/// call; use those with `Built::highlight` unless you need the raw ranges.
pub fn highlight(src: &str, lang: Lang, pal: &Palette) -> Vec<(Range<usize>, Color)> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    // the last identifier seen, so `class Foo` and `foo(` can be told from plain words
    let mut prev = "";
    while i < b.len() {
        let c = b[i];
        // comments: `//..` and `/* .. */` (nested in WGSL)
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            let end = src[i..].find('\n').map_or(src.len(), |n| i + n);
            out.push((i..end, pal.comment));
            i = end;
            prev = "";
            continue;
        }
        if c == b'/' && b.get(i + 1) == Some(&b'*') {
            let end = block_comment_end(b, i, lang == Lang::Wgsl);
            out.push((i..end, pal.comment));
            i = end;
            prev = "";
            continue;
        }
        // strings: JSON has `".."` only; JS also `'..'` and `` `..` ``
        if c == b'"' || (lang == Lang::JavaScript && (c == b'\'' || c == b'`')) {
            let end = string_end(b, i, c);
            let color = if lang == Lang::Json && key_at(b, end) {
                pal.property
            } else {
                pal.string
            };
            out.push((i..end, color));
            i = end;
            prev = "";
            continue;
        }
        // numbers
        if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let end = number_end(b, i);
            out.push((i..end, pal.number));
            i = end;
            prev = "";
            continue;
        }
        // WGSL attributes / JS decorators: `@name`
        if c == b'@' {
            let mut j = i + 1;
            while j < b.len() && is_ident(b[j]) {
                j += 1;
            }
            if j > i + 1 {
                out.push((i..j, pal.attr));
                i = j;
                prev = "";
                continue;
            }
            i += 1;
            continue;
        }
        // identifiers and keywords
        if is_ident_start(c) {
            let mut j = i + 1;
            while j < b.len() && is_ident(b[j]) {
                j += 1;
            }
            let word = &src[i..j];
            if let Some(color) = classify(lang, word, prev, b, j, pal) {
                out.push((i..j, color));
            }
            prev = word;
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

/// The color for the identifier `word` (`start..j` of `b`, `j` = its end), given the identifier
/// before it. `None` keeps the normal text color.
fn classify(
    lang: Lang,
    word: &str,
    prev: &str,
    b: &[u8],
    j: usize,
    pal: &Palette,
) -> Option<Color> {
    match lang {
        Lang::Wgsl => {
            if WGSL_KEYWORDS.contains(&word) {
                Some(pal.keyword)
            } else if WGSL_TYPES.contains(&word) || wgsl_type_pattern(word) {
                Some(pal.ty)
            } else if WGSL_BUILTINS.contains(&word) {
                Some(pal.func)
            } else if called(b, j) {
                // a call of one of the shader's own functions
                Some(pal.func)
            } else {
                None
            }
        }
        Lang::Json => {
            if JSON_KEYWORDS.contains(&word) {
                Some(pal.keyword)
            } else {
                None
            }
        }
        Lang::JavaScript => {
            if JS_KEYWORDS.contains(&word) {
                Some(pal.keyword)
            } else if JS_TYPES.contains(&word) {
                Some(pal.ty)
            } else if JS_BUILTINS.contains(&word) {
                Some(pal.func)
            } else if matches!(
                prev,
                "class" | "interface" | "enum" | "type" | "extends" | "implements"
            ) {
                // the name being declared
                Some(pal.ty)
            } else if called(b, j) {
                Some(pal.func)
            } else {
                None
            }
        }
    }
}

/// The general-purpose highlighter behind [`Palette::keywords`]: words from `words` are
/// keywords; comments, strings and numbers are colored like in the other languages.
pub fn highlight_keywords(
    src: &str,
    words: &[String],
    pal: &Palette,
) -> Vec<(Range<usize>, Color)> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            let end = src[i..].find('\n').map_or(src.len(), |n| i + n);
            out.push((i..end, pal.comment));
            i = end;
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            let end = block_comment_end(b, i, false);
            out.push((i..end, pal.comment));
            i = end;
        } else if c == b'"' || c == b'\'' {
            let end = string_end(b, i, c);
            out.push((i..end, pal.string));
            i = end;
        } else if c.is_ascii_digit()
            || (c == b'.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()))
        {
            let end = number_end(b, i);
            out.push((i..end, pal.number));
            i = end;
        } else if is_ident_start(c) {
            let mut j = i + 1;
            while j < b.len() && is_ident(b[j]) {
                j += 1;
            }
            if words.iter().any(|w| w == &src[i..j]) {
                out.push((i..j, pal.keyword));
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

/// Is the identifier ending at `j` immediately followed by `(` (a call)?
fn called(b: &[u8], j: usize) -> bool {
    let mut k = j;
    while k < b.len() && (b[k] == b' ' || b[k] == b'\t') {
        k += 1;
    }
    b.get(k) == Some(&b'(')
}

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// End of a block comment starting at `i` (`/*`): past the closing `*/`, or end of input when
/// unterminated. `nest` counts nested `/* .. */` (WGSL allows them); without nesting the first
/// `*/` closes it.
fn block_comment_end(b: &[u8], i: usize, nest: bool) -> usize {
    let mut j = i + 2;
    let mut depth = 1usize;
    while j < b.len() {
        if b[j] == b'/' && b.get(j + 1) == Some(&b'*') {
            depth += 1;
            j += 2;
        } else if b[j] == b'*' && b.get(j + 1) == Some(&b'/') {
            depth -= 1;
            j += 2;
            if depth == 0 || !nest {
                return j;
            }
        } else {
            j += 1;
        }
    }
    b.len()
}

/// End of a string literal starting at `i` with quote byte `quote` (`'`, `"` or `` ` ``):
/// past the closing quote, or end of input when unterminated. `\` escapes the next byte.
fn string_end(b: &[u8], i: usize, quote: u8) -> usize {
    let mut j = i + 1;
    while j < b.len() {
        if b[j] == b'\\' {
            j += 2;
        } else if b[j] == quote {
            return j + 1;
        } else {
            j += 1;
        }
    }
    b.len()
}

/// Is the string ending at `end` a JSON property key (followed by `:` ignoring whitespace)?
fn key_at(b: &[u8], end: usize) -> bool {
    let mut j = end;
    while j < b.len() && matches!(b[j], b' ' | b'\t' | b'\n' | b'\r') {
        j += 1;
    }
    b.get(j) == Some(&b':')
}

/// End of a number literal at `i`: digits, `_` separators, hex/binary/octal (`0x..`), `1.5`
/// (a `.` only when a digit follows, so `1.foo` stops at `1`), exponents `1e-5`.
fn number_end(b: &[u8], i: usize) -> usize {
    let mut j = i + 1;
    while j < b.len() {
        let c = b[j];
        if c.is_ascii_alphanumeric() || c == b'_' {
            j += 1;
        } else if c == b'.' && b.get(j + 1).is_some_and(|d| d.is_ascii_digit()) {
            j += 1;
        } else if (c == b'+' || c == b'-') && (b[j - 1] == b'e' || b[j - 1] == b'E') {
            j += 1;
        } else {
            break;
        }
    }
    j
}

/// `vec2`, `vec3<f32>`, `mat4x4`, the `vec3f` / `mat2x2h` aliases: WGSL spells them by pattern.
fn wgsl_type_pattern(word: &str) -> bool {
    let rest = match word
        .strip_prefix("vec")
        .or_else(|| word.strip_prefix("mat"))
    {
        Some(r) => r,
        None => return false,
    };
    let mut c = rest.chars();
    match (c.next(), c.next()) {
        // matRxM (a trailing suffix letter like mat4x4f is fine)
        (Some(a), Some(b)) if a.is_ascii_digit() && b == 'x' => {
            matches!(c.next(), Some(d) if d.is_ascii_digit())
        }
        // vecN, and the vec3f / vec4h-style aliases
        (Some(a), _) if a.is_ascii_digit() => true,
        _ => false,
    }
}

const WGSL_KEYWORDS: &[&str] = &[
    "fn", "let", "var", "const", "struct", "alias", "return", "if", "else", "for", "loop", "while",
    "break", "continue", "discard", "switch", "case", "default", "true", "false", "enable",
    "requires",
];

const WGSL_TYPES: &[&str] = &[
    "f32",
    "i32",
    "u32",
    "bool",
    "array",
    "ptr",
    "atomic",
    "sampler",
    "sampler_comparison",
    "texture",
    "texture_1d",
    "texture_2d",
    "texture_3d",
    "texture_cube",
    "texture_depth_2d",
    "depth_texture",
];

const WGSL_BUILTINS: &[&str] = &[
    "abs",
    "acos",
    "asin",
    "atan",
    "atan2",
    "ceil",
    "clamp",
    "cos",
    "cosh",
    "cross",
    "distance",
    "dot",
    "exp",
    "exp2",
    "floor",
    "fract",
    "fround",
    "length",
    "log",
    "log2",
    "max",
    "min",
    "mix",
    "normalize",
    "pow",
    "reflect",
    "refract",
    "round",
    "sign",
    "sin",
    "sinh",
    "smoothstep",
    "sqrt",
    "step",
    "tan",
    "tanh",
    "transpose",
    "determinant",
    "faceforward",
    "fwidth",
    "all",
    "any",
    "select",
    "bitcast",
    "countOneBits",
    "countTrailingZeros",
    "countLeadingZeros",
    "firstLeadingBit",
    "firstTrailingBit",
    "reverseBits",
    "pack4x8unorm",
    "unpack4x8unorm",
    "textureSample",
    "textureSampleLevel",
    "textureDimensions",
    "textureLoad",
    "textureStore",
];

const JSON_KEYWORDS: &[&str] = &["true", "false", "null"];

const JS_KEYWORDS: &[&str] = &[
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "export",
    "extends",
    "finally",
    "for",
    "from",
    "function",
    "get",
    "if",
    "import",
    "in",
    "instanceof",
    "let",
    "new",
    "of",
    "return",
    "set",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
    // TypeScript-only, colored as keywords like in most editors
    "as",
    "declare",
    "implements",
    "interface",
    "is",
    "keyof",
    "namespace",
    "private",
    "protected",
    "public",
    "readonly",
    "satisfies",
    "type",
];

/// TypeScript primitive types.
const JS_TYPES: &[&str] = &[
    "string", "number", "boolean", "any", "unknown", "never", "object", "symbol", "bigint",
];

/// Global objects and values; colored like function calls.
const JS_BUILTINS: &[&str] = &[
    "Array",
    "BigInt",
    "Boolean",
    "Date",
    "Error",
    "Infinity",
    "Intl",
    "JSON",
    "Map",
    "Math",
    "NaN",
    "Number",
    "Object",
    "Promise",
    "Proxy",
    "Reflect",
    "RegExp",
    "Set",
    "String",
    "Symbol",
    "TypeError",
    "URIError",
    "WeakMap",
    "WeakSet",
    "WeakRef",
    "console",
    "decodeURI",
    "decodeURIComponent",
    "encodeURI",
    "encodeURIComponent",
    "eval",
    "globalThis",
    "isNaN",
    "parseFloat",
    "parseInt",
    "process",
    "structuredClone",
    "undefined",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn pal() -> Palette {
        Palette::dark()
    }

    /// (text, color) pairs for the ranges `highlight` returned.
    fn got(src: &str, lang: Lang) -> Vec<(&str, Color)> {
        let p = pal();
        highlight(src, lang, &p)
            .into_iter()
            .map(|(r, c)| (&src[r], c))
            .collect()
    }

    fn has(src: &str, lang: Lang, text: &str, color: Color) -> bool {
        got(src, lang)
            .iter()
            .any(|(t, c)| *t == text && *c == color)
    }

    #[test]
    fn wgsl_colors_keywords_types_builtins_attrs_and_calls() {
        let p = pal();
        let src = "@group(0) @binding(1) var<uniform> u: Params;\n\
                   fn main() { let s = smoothstep(0.0, 1.0, x); helper(s); }";
        assert!(has(src, Lang::Wgsl, "@group", p.attr));
        assert!(has(src, Lang::Wgsl, "var", p.keyword));
        assert!(has(src, Lang::Wgsl, "fn", p.keyword));
        assert!(!has(src, Lang::Wgsl, "Params", p.ty)); // a user struct name stays normal
        assert!(has(src, Lang::Wgsl, "smoothstep", p.func));
        assert!(has(src, Lang::Wgsl, "helper", p.func)); // a call of the shader's own fn
        assert!(has(src, Lang::Wgsl, "main", p.func));
    }

    #[test]
    fn wgsl_type_patterns() {
        let p = pal();
        for w in [
            "vec2", "vec3", "vec4", "mat3x3", "mat4x4", "vec3f", "mat2x2h",
        ] {
            assert!(wgsl_type_pattern(w), "{w} should be a type");
        }
        assert!(!wgsl_type_pattern("vector"));
        assert!(!wgsl_type_pattern("match"));
        let src = "let m = mat4x4<f32>(1.0);";
        assert!(has(src, Lang::Wgsl, "mat4x4", p.ty));
    }

    #[test]
    fn wgsl_comments_and_numbers() {
        let p = pal();
        assert!(has("// hi", Lang::Wgsl, "// hi", p.comment));
        assert!(has(
            "/* a /* b */ still */",
            Lang::Wgsl,
            "/* a /* b */ still */",
            p.comment
        ));
        // JS comments do not nest: the first */ closes
        assert!(has(
            "/* a /* b */ still */",
            Lang::JavaScript,
            "/* a /* b */",
            p.comment
        ));
        assert!(has("1.5e-3", Lang::Wgsl, "1.5e-3", p.number));
        assert!(has("0x1F", Lang::JavaScript, "0x1F", p.number));
        assert!(has("1_000", Lang::JavaScript, "1_000", p.number));
    }

    #[test]
    fn unterminated_comments_and_strings_are_clamped() {
        let src = "let a = 1; /* open";
        let p = pal();
        assert!(has(src, Lang::Wgsl, "/* open", p.comment));
        let src2 = "let s = \"open";
        assert!(has(src2, Lang::Wgsl, "\"open", p.string));
        let src3 = "const s = 'open";
        assert!(has(src3, Lang::JavaScript, "'open", p.string));
    }

    #[test]
    fn js_colors_keywords_types_builtins_and_declarations() {
        let p = pal();
        let src = "import { x } from 'y';\n\
                   class Foo extends Bar {\n\
                   \x20 constructor() { super(); }\n\
                   }\n\
                   const f = (a: number) => Math.max(a, 1);";
        assert!(has(src, Lang::JavaScript, "import", p.keyword));
        assert!(has(src, Lang::JavaScript, "class", p.keyword));
        assert!(has(src, Lang::JavaScript, "Foo", p.ty));
        assert!(has(src, Lang::JavaScript, "extends", p.keyword));
        assert!(has(src, Lang::JavaScript, "Bar", p.ty));
        assert!(has(src, Lang::JavaScript, "number", p.ty));
        assert!(has(src, Lang::JavaScript, "Math", p.func));
        assert!(has(src, Lang::JavaScript, "max", p.func)); // a call
        assert!(has(src, Lang::JavaScript, "'y'", p.string));
        assert!(has(src, Lang::JavaScript, "super", p.keyword));
    }

    #[test]
    fn js_strings_with_escapes_and_templates() {
        let p = pal();
        assert!(has(
            r#"let a = "x\"y";"#,
            Lang::JavaScript,
            r#""x\"y""#,
            p.string
        ));
        assert!(has(
            "let a = `a ${b} c`;",
            Lang::JavaScript,
            "`a ${b} c`",
            p.string
        ));
        // a quote inside a string does not end it early
        let src = "let a = \"it's\"; let b = 2;";
        assert!(has(src, Lang::JavaScript, "\"it's\"", p.string));
        assert!(has(src, Lang::JavaScript, "2", p.number));
    }

    #[test]
    fn json_keys_values_numbers_and_keywords() {
        let p = pal();
        let src = "{\n  \"name\": \"ann\",\n  \"ok\": true,\n  \"n\": -1.5e3,\n  \"z\": null\n}";
        assert!(has(src, Lang::Json, "\"name\"", p.property));
        assert!(has(src, Lang::Json, "\"ok\"", p.property));
        assert!(has(src, Lang::Json, "\"ann\"", p.string));
        assert!(has(src, Lang::Json, "true", p.keyword));
        assert!(has(src, Lang::Json, "null", p.keyword));
        // the minus sign is not part of the number: `1.5e3` is
        assert!(!has(src, Lang::Json, "-1.5e3", p.number));
        assert!(has(src, Lang::Json, "1.5e3", p.number));
        // a string that is not followed by `:` is a value, not a key
        let src2 = "[\"a\", \"b\"]";
        assert!(!has(src2, Lang::Json, "\"a\"", p.property));
        assert!(has(src2, Lang::Json, "\"a\"", p.string));
    }

    #[test]
    fn keywords_highlighter_for_other_languages() {
        let p = pal();
        let words = ["SELECT", "FROM", "WHERE"];
        let src = "SELECT * -- pick\nFROM t WHERE x = 1; /* c */";
        let ws: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        let out = highlight_keywords(src, &ws, &p);
        let has = |t: &str, c: Color| out.iter().any(|(r, col)| &src[r.clone()] == t && *col == c);
        assert!(has("SELECT", p.keyword));
        assert!(has("FROM", p.keyword));
        assert!(has("WHERE", p.keyword));
        assert!(!has("-- pick", p.comment)); // `--` is not a comment here
        assert!(has("1", p.number));
        let src2 = "SELECT 'a b'";
        let ws2 = vec!["SELECT".to_string()];
        let out2 = highlight_keywords(src2, &ws2, &p);
        assert!(
            out2.iter()
                .any(|(r, c)| &src2[r.clone()] == "'a b'" && *c == p.string)
        );
    }

    #[test]
    fn highlighter_closures_work() {
        let hl = pal().highlighter(Lang::Json);
        let out = hl(r#"{"a": 1}"#);
        assert!(!out.is_empty());
        let kw = pal().keywords(&["fn"]);
        assert!(!kw("fn main() {}").is_empty());
    }

    #[test]
    fn ranges_are_on_char_boundaries_with_unicode() {
        let src = "// ünicöde\nlet s = \"héllo ✓\"; let n = 42;";
        for lang in [Lang::Wgsl, Lang::Json, Lang::JavaScript] {
            for (r, _) in highlight(src, lang, &pal()) {
                assert!(src.is_char_boundary(r.start), "{lang:?} start {r:?}");
                assert!(src.is_char_boundary(r.end), "{lang:?} end {r:?}");
            }
        }
    }

    #[test]
    fn empty_input_yields_nothing() {
        for lang in [Lang::Wgsl, Lang::Json, Lang::JavaScript] {
            assert!(highlight("", lang, &pal()).is_empty());
        }
        assert!(highlight_keywords("", &[], &pal()).is_empty());
    }
}
