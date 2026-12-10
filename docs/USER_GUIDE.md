# meowrust user guide (alpha)

meowrust is a small web browser in Rust built on the Blitz engine. This guide covers what you can do with it
today. Everything here was checked against the code (`crates/meow-shell/src/main.rs`, `nav.rs`, `interact.rs`,
`crates/meow-nav`) and `docs/KNOWN_ISSUES.md`; a window could not be driven by hand while writing it, so the
behaviour of real key presses and clicks comes from reading that code, not from watching it run.

## Build and run

You need a recent stable Rust (the project is built with 1.99.0, edition 2024), a C toolchain, `pkg-config`, and
the fontconfig and freetype development libraries. On NixOS:
`nix-shell -p cargo rustc gcc pkg-config fontconfig freetype`.

```sh
cargo build --release --workspace
./target/release/meow-shell <page>            # the browser window
./target/release/meow dump <page>             # no window: print the parsed tree and the title
```

`<page>` is an `http://` or `https://` URL, or a path to a local HTML file. The window needs a display and a
graphics adapter that wgpu can use (Vulkan or similar). With none, `meow-shell` prints
`meow-shell: no usable wgpu adapter ...` and exits with status 1 instead of opening a window.

Exit codes of both programs: `0` ok, `1` the page could not be read (for `meow-shell`, also: the window cannot
start), `2` wrong usage. `meow-shell <page> --frames N` draws N frames and exits; it exists for tests.

## Keyboard

Shortcuts the browser itself handles:

| Keys | What it does |
|---|---|
| Ctrl+L | Start typing an address (the current URL is pre-selected, so typing replaces it) |
| Enter | Load the address you typed |
| Esc | Cancel typing an address |
| Backspace or Delete | Delete in the address (it deletes from the end) |
| Ctrl+A | Select the whole typed address |
| Alt+Left / Alt+Right | Back / forward |
| Alt+Home | Go to the page the browser opened with |
| Ctrl+= / Ctrl+- | Zoom the page in / out, 10% a step (25% to 500%) |
| Ctrl+0 | Zoom back to 100% |
| Ctrl+R or F5 | Reload |
| Ctrl+T | New tab, then type its address |
| Ctrl+W | Close the tab (closing the last tab quits) |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Ctrl+1 ... Ctrl+9 | Go to tab 1 ... 9 |

Scrolling keys (they go to the page instead when a text field on the page has focus):

| Keys | What it does |
|---|---|
| Up / Down | Scroll 40 px |
| Page Up / Page Down | Scroll 90% of the window height |
| Space / Shift+Space | Page down / page up |
| Home / End | Top / bottom of the page |

While you are typing an address, only the address keys above work; the tab shortcuts are ignored until you
press Enter or Esc. Pasting into the address is not supported.

The address you type is shown in the window title (`Go to: ...`), not in a box. With no address being typed the
title reads `[tab/tabs] page title - meow`.

Note for small keyboards: back and forward are Alt+Left / Alt+Right (and the mouse's side buttons); the start
page is Alt+Home, and scrolling is only the keys in the second table (Space and Shift+Space work without
arrow, Page or Home/End keys). Reload also has Ctrl+R. There are no other alternative bindings yet.

## Mouse

- Left click a link: open it in the current tab.
- Middle click, or Ctrl+left click, a link: open it in a new tab behind the current one.
- Back and forward side buttons (the mouse's buttons 4 and 5, if it has them): back and forward.
- Wheel: scrolls the page (handled by the window library).
- Click a text box on a page and type into it.

## What you can type as an address

- `https://example.com/` or `http://...`: used as is.
- `example.com`: becomes `https://example.com/`. `localhost` and IP addresses become `http://...` instead.
- A path to a file that exists (relative to where you started the browser) or `file:///...`: opens the file.
- Anything else is an error page. There is no search; the address bar never turns text into a web search.

A link on a web page may open `http`/`https` pages. A link to a `file://` page works only from a page that is
itself a local file; other link types (such as `javascript:`) are refused with a message.

When a page cannot be loaded you get a "Cannot load this page" page that names the address and says why
(server not found, could not connect, timed out, HTTP status, too large, file unreadable, bad address). A
failed load is not added to history, so Alt+Left still returns to the previous page.

## What works

- HTML and CSS rendering through Blitz (box model, flexbox, floats, margin collapsing, positioning, overflow).
- External stylesheets and images load for web pages and for local files (web fonts from `@font-face` go
  through the same loader but have not been checked by hand). Images: **PNG only**.
- History: back, forward, reload. Several tabs, each with its own history.
- Page zoom with Ctrl+= / Ctrl+- / Ctrl+0. It belongs to the tab: switching tabs and loading a page in
  the same tab keep it.
- Text boxes, and forms submitted with GET or POST (on `http`/`https` pages). A POST sends the fields the way the
  form's `enctype` says (`application/x-www-form-urlencoded`, or `multipart/form-data` for text fields), with the
  site's cookies, and the page that answers becomes the new page. Going back, forward or reloading onto that page
  shows a "This page was the result of a form submit" notice instead of sending the form again.
- JavaScript (an embedded QuickJS): inline and external classic scripts, DOM lookups and edits, events
  (`click`, `keydown`, `input`, `submit`, `DOMContentLoaded`, `load`, ...), `setTimeout`/`setInterval`/
  `requestAnimationFrame`. A script is stopped after 2 seconds and a page's script memory is capped at 64 MiB.
- Broken HTML, odd encodings, hostile CSS and very large pages are covered by the project's bad-page tests
  (`cargo test -p meow-corpus`) and do not crash it, with the exception below.

## What does not work yet

From `docs/KNOWN_ISSUES.md`:

- **Very deep nesting crashes the browser.** About 450 nested block elements (or thousands of nested inline
  ones) overflow the stack and close the program. Measured in a debug build.
- Forms on a `file://` page do nothing, forms that ask for PUT/DELETE are dropped, and a file input is not uploaded.
- `target="_blank"` is ignored: every link opens in the same tab.
- The address bar is the window title: no mouse focus, cursor movement, paste or selection.
- Loading is done on the window's own thread, so a slow server freezes the window for up to 30 seconds.
- No visible tab strip; background tabs load synchronously.
- JavaScript has no `fetch`/XHR, `localStorage`, modules, `history`, `window.open`, or `getComputedStyle`;
  see the long entry in `docs/KNOWN_ISSUES.md` for the exact list.
- Images other than PNG show as nothing.
- No bookmarks, downloads, history page, settings, or cookies/login handling that you can rely on.

## Reporting a bug

Open an issue on the project's repository (https://github.com/eulfn/meowrust). If issues are not enabled
there, send the same details to whoever gave you the build. Please include:

1. The exact command, and the address or file you opened. For a page that crashes or looks wrong, the smallest
   HTML you can reduce it to is the most useful thing you can attach.
2. Everything the program printed to the terminal. `meow-shell` prints one `meow-shell: ...` line on a failure
   and exits with status 1; JavaScript errors are printed as `meow-js: ...`.
3. Whether `./target/release/meow dump <page>` also fails. If it does, the problem is in loading or parsing
   rather than in the window.
4. The commit you built (`git rev-parse --short HEAD`), your operating system, and your graphics adapter if
   the window did not open.
