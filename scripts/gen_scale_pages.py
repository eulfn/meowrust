#!/usr/bin/env python3
"""Generate table pages at several article counts, to read the layout-cost scaling
curve on `bench/pages/large.html`'s structure. Same `article()` markup as
`scripts/gen_pages.py`, so the pages are comparable to the committed fixtures.

This is the committed generator for the pages docs/ARCHITECTURE.md's "The
`large.html` layout cost" section quotes; before it existed, that table was only
reproducible from the gitignored `ref/` spike. Run from the repository root:

    python3 scripts/gen_scale_pages.py [OUT_DIR]

OUT_DIR defaults to `bench/out/scale`, which `.gitignore` ignores (`/bench/out/`).
The bytes are the same on every run.
"""

import sys
from pathlib import Path

DEFAULT_OUT = Path(__file__).resolve().parent.parent / "bench" / "out" / "scale"

PARAGRAPH = (
    "meowrust is a browser engine written in Rust. This paragraph is filler, so the "
    "parser has real text nodes, attributes and nested tables to walk over."
)


def head(name: str) -> str:
    return (
        "<!doctype html>\n"
        '<html lang="en">\n'
        "<head>\n"
        '<meta charset="utf-8">\n'
        f"<title>meowrust bench: {name}</title>\n"
        "</head>\n"
        "<body>\n"
        '<header id="top" class="site-header">\n'
        f"<h1>meowrust bench: {name}</h1>\n"
        "</header>\n"
        "<main>\n"
    )


FOOT = "</main>\n</body>\n</html>\n"


def article(index: int) -> str:
    rows = "".join(
        f'        <tr><td class="cell">{index}.{row}</td>'
        f'<td class="value">{row * 7}</td></tr>\n'
        for row in range(1, 5)
    )
    return (
        f'  <article id="entry-{index}" class="entry">\n'
        f"    <h2>Entry {index}</h2>\n"
        f"    <p>{PARAGRAPH}</p>\n"
        '    <table class="entry-data">\n'
        "      <thead><tr><th>cell</th><th>value</th></tr></thead>\n"
        "      <tbody>\n"
        f"{rows}"
        "      </tbody>\n"
        "    </table>\n"
        "  </article>\n"
    )


def main() -> None:
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_OUT
    out.mkdir(parents=True, exist_ok=True)
    for n in (200, 400, 800, 1614):
        text = head(f"scale-{n}") + "".join(article(i) for i in range(n)) + FOOT
        path = out / f"n{n}.html"
        path.write_text(text, encoding="utf-8", newline="\n")
        print(f"{path} {len(text.encode('utf-8'))} bytes articles={n}")


if __name__ == "__main__":
    main()
