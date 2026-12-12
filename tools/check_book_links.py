#!/usr/bin/env python3
"""Fail when a relative link in the book points at a file that does not exist, or a page is
missing from SUMMARY.md."""
import re, pathlib, sys
src = pathlib.Path(__file__).resolve().parent.parent / "docs/book/src"
bad = []
summary = (src / "SUMMARY.md").read_text()
for md in src.rglob("*.md"):
    rel = md.relative_to(src).as_posix()
    if md.name != "SUMMARY.md" and rel not in summary:
        bad.append(f"{rel}: not in SUMMARY.md")
    for target in re.findall(r"\]\(([^)#\s]+)(?:#[^)]*)?\)", md.read_text()):
        if re.match(r"\w+://|mailto:", target):
            continue
        if "/img/" in target:  # screenshots come from tools/screenshots.ps1
            continue
        if not (md.parent / target).resolve().exists():
            bad.append(f"{rel}: broken link {target}")
print("\n".join(bad) or "book links ok")
sys.exit(1 if bad else 0)
