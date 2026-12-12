#!/usr/bin/env python3
"""Generate the API reference pages of the book from the rustdoc comments, so they stay complete.

    python3 tools/gen_book_reference.py

Writes docs/book/src/reference/{styled,element,overlay}.md. Run it after adding or changing a method on
`Styled` (crates/gui-style) or `Element` (crates/gui-ui). The checks in tools/check_docs.py fail
when a public method is missing a doc comment.
"""
import re, pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "docs/book/src/reference"


def methods(text, start, end, pub, top_only=False):
    """(section, name, signature, doc) for each method between two markers."""
    body = text[start:end].split("\n")
    out, doc, section, i = [], [], "General", 0
    while i < len(body):
        raw = body[i]
        l = raw.strip()
        if top_only and raw[:1] == " " and not l.startswith("///"):
            doc = []
            i += 1
            continue
        m = re.match(r"// ---- (.+?) ----", l)
        if m:
            section = m.group(1).capitalize()
        elif l.startswith("///"):
            doc.append(l[3:].strip())
        elif l.startswith("#["):
            pass
        else:
            pat = r"pub fn (\w+)" if pub else r"fn (\w+)"
            m = re.match(pat, l)
            if m:
                sig = l
                while "{" not in sig and ";" not in sig and i + 1 < len(body):
                    i += 1
                    sig += " " + body[i].strip()
                sig = re.split(r"\s*[{;]", sig)[0]
                sig = re.sub(r"^pub ", "", sig)
                sig = re.sub(r"\bmut self\b", "self", sig)
                if m.group(1) != "style_mut":
                    out.append((section, m.group(1), sig, " ".join(doc)))
            doc = []
        i += 1
    return out


def page(title, intro, items):
    lines = [f"# {title}", "", intro, ""]
    cur = None
    for section, name, sig, doc in items:
        if section != cur:
            lines += [f"## {section}", ""]
            cur = section
        lines += [f"### `{name}`", "", "```rust", sig, "```", "", doc or "_Undocumented._", ""]
    return "\n".join(lines)


# (output, title, intro, [(source, marker or None for top-level functions)])
EXTRA = [
    ("window", "Window control", "`gui::window()` returns a handle with these methods. Setters take effect right after the current `update` returns; sizes and positions are logical px. With no window (tests) every call is a no-op.",
     [("crates/gui-core/src/window.rs", "impl Window {")]),
    ("toast", "Toast functions and builder", "Show a toast from `update` with `gui::toast(..)`; build richer ones with `Toast::new(..)`.",
     [("crates/gui-ui/src/toast.rs", "impl Toast {"), ("crates/gui-ui/src/toast.rs", None)]),
    ("tray", "System tray", "`gui::tray()` controls the notification-area icon; describe it with `TraySpec`.",
     [("crates/gui-core/src/tray.rs", "impl TrayIcon {"), ("crates/gui-core/src/tray.rs", "impl TrayItem {"),
      ("crates/gui-core/src/tray.rs", "impl TraySpec {"), ("crates/gui-core/src/tray.rs", "impl Tray {")]),
    ("fonts", "Fonts (`gui::font`)", "Register fonts and set the default family.",
     [("crates/gui-core/src/font.rs", None)]),
    ("proxy", "Proxy (messages from other threads)", "Send messages into `update` from any thread.",
     [("crates/gui-core/src/proxy.rs", "impl<M: Send + 'static> Proxy<M> {"), ("crates/gui-core/src/proxy.rs", None)]),
    ("theme-api", "Theme functions (`widgets::theme`)", "Define, apply and query themes, and derive colors from the palette.",
     [("crates/gui-widgets/src/theme.rs", None)]),
    ("fx", "Shader effects (`gui::fx`)", "Register WGSL post-processing shaders and run them over the window; see the guide for the shader contract.",
     [("crates/gui-core/src/fx.rs", "impl Effect {"), ("crates/gui-core/src/fx.rs", None)]),
    ("text-field", "TextField", "The editing state behind `text_input` / `text_area`; keep one in your model.",
     [("crates/gui-widgets/src/text_field.rs", "impl TextField {")]),
]


def region(text, marker):
    if marker is None:
        return methods(text.split("#[cfg(test)]")[0], 0, len(text), True, True)
    a = text.index(marker)
    b = text.index("\n}\n", a)
    return methods(text, a, b, True)


def extras():
    for out, title, intro, srcs in EXTRA:
        items = []
        for f, marker in srcs:
            items += region((ROOT / f).read_text(), marker)
        (OUT / f"{out}.md").write_text(page(title, intro + " Generated from the source by `tools/gen_book_reference.py`.", items))


def main():
    extras()
    OUT.mkdir(parents=True, exist_ok=True)
    s = (ROOT / "crates/gui-style/src/lib.rs").read_text()
    a = s.index("pub trait Styled")
    b = s.index("\n}\n", a)
    (OUT / "styled.md").write_text(page(
        "Styling methods",
        "Every method of the `Styled` trait, which `Element`, every widget (`Built`) and `StyleRefinement` "
        "implement. Lengths are in scale units (1 unit = 4 px) unless the name says `_px`. "
        "Generated from the source by `tools/gen_book_reference.py`.",
        methods(s, a, b, False)))
    e = (ROOT / "crates/gui-ui/src/element.rs").read_text()
    a = e.index("impl<M> Element<M> {")
    b = e.index("\nimpl<M> Styled for Element<M>")
    (OUT / "element.md").write_text(page(
        "Element methods",
        "Everything you can call on an element (`div()`, `text(..)`, a widget being built) besides "
        "styling: events, focus, overlays, animation, identity. Generated from the source by "
        "`tools/gen_book_reference.py`.",
        methods(e, a, b, True)))
    a = e.index("impl<M> Overlay<M> {")
    b = e.index("\nimpl<M> Element<M> {")
    (OUT / "overlay.md").write_text(page(
        "Overlay methods",
        "What you can set on an `Overlay` (a popup, menu or dialog layer) before attaching it with "
        "`.overlay(..)` / `.overlay_if(..)`. Generated from the source by `tools/gen_book_reference.py`.",
        methods(e, a, b, True)))


def check():
    """Exit 1 when a generated page is stale or a method has no doc comment."""
    import subprocess, sys
    before = {p: p.read_text() for p in OUT.glob("*.md")} if OUT.exists() else {}
    main()
    bad = [p.name for p in OUT.glob("*.md") if before.get(p) != p.read_text()]
    missing = [(p.name, l) for p in OUT.glob("*.md") for l in p.read_text().split("\n") if "_Undocumented._" in l]
    if bad:
        print("stale (regenerated now, commit them):", ", ".join(bad))
    if missing:
        print("methods without a doc comment:", [m[0] for m in missing])
    sys.exit(1 if bad or missing else 0)


if __name__ == "__main__":
    import sys
    check() if "--check" in sys.argv else main()
