#!/usr/bin/env python3
"""Prints the release notes of a version, taken from the changelog in web/index.html.

usage: scripts/changelog.py X.Z.Y
"""
import html
import pathlib
import re
import sys


def notes(page: str, version: str) -> str:
    card = re.search(
        r'<article class="card"><h2>%s(?: devbuild)?</h2><ul>(.*?)</ul>' % re.escape(version),
        page,
        re.S,
    )
    if not card:
        return ""
    sections = []
    for language, title in (("en", "Changes"), ("es", "Cambios")):
        entries = re.findall(r'<span class="%s"[^>]*>(.*?)</span>' % language, card.group(1), re.S)
        lines = [f"- {html.unescape(re.sub(r'<[^>]+>', '', entry)).strip()}" for entry in entries]
        if lines:
            sections.append("\n".join([f"## {title}", "", *lines]))
    return "\n\n".join(sections)


if __name__ == "__main__":
    root = pathlib.Path(__file__).resolve().parent.parent
    text = notes((root / "web" / "index.html").read_text(encoding="utf-8"), sys.argv[1])
    if not text:
        sys.exit(f"web/index.html has no changelog entry for {sys.argv[1]}")
    print(text)
