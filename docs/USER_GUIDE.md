# meowrust user guide (alpha)

meowrust is a web browser: a window that loads a page over `https`, or a file from your disk, and lets you
click links, use tabs, fill in forms and run a page's JavaScript. It is an early version — an *alpha* — so
expect pages that look wrong and features that are missing; the last section lists what does not work.

This guide is written for someone who is not a programmer. You need to type two commands once to build the
browser; after that it is one command to start it.

Everything here was checked against the code (`crates/meow-shell`, `crates/meow-nav`, `crates/meow-net`,
`crates/meow-js`) on 2026-12-15. Where the code and an older document disagreed, the code won.

## Build it (once)

You need Linux with a graphical desktop (Wayland or X11) and a graphics card with a driver the renderer can
use — Vulkan or OpenGL through wgpu; the project is developed and tested on Intel integrated graphics. Only
to *build* it you also need a Rust toolchain.

1. Install Rust, if you do not have it: follow https://rustup.rs (one command, then close and reopen your
   terminal). The project is built with the stable toolchain, version 1.99.0, edition 2024.
2. Install the build tools your distribution needs. On Debian/Ubuntu:

   ```sh
   sudo apt install build-essential pkg-config libfontconfig-dev libfreetype-dev
   ```

   On NixOS: `nix-shell -p cargo rustc gcc pkg-config fontconfig freetype`.
3. In the folder you downloaded the project into, run:

   ```sh
   cargo build --release
   ```

   The first build downloads and compiles a lot (the rendering engine, the layout engine, the JavaScript
   engine); on a laptop it takes tens of minutes. Later builds are seconds.

The result is one program: `./target/release/meow-shell`.

## Start it

```sh
./target/release/meow-shell                  # opens the start page
./target/release/meow-shell example.com      # or any address or file
./target/release/meow-shell ~/notes/page.html
```

- With no address it shows a small **start page**: a search box and your most recent bookmarks. It also
  reopens the tabs of your last run (up to 16 of them, http/https pages only).
- An address can be a full URL (`https://example.com/`), a bare host name (`example.com`), `localhost` or an
  IP address, or a path to a file on your disk.
- If the window cannot open — no display server, or no usable graphics adapter — the program prints one
  line starting `meow-shell:` that says why, and exits with status 1. It does not hang and it does not
  leave a half-open window.

There is one extra option, for scripts and tests: `--frames N` draws N frames and then exits, printing
`rendered N frames` and the graphics adapter it used — that is how the project's own headless check
(`scripts/headless_window.sh`) proves the window works without a screen. You will not need it as a user.

Exit status: `0` means it ran, `1` means the page could not be read or the window could not start, `2` means
the command line was wrong (for example a misspelled option).

## The window

There is one window, no menus and no toolbar. What a browser usually draws in two places is drawn in the
window title:

- **The address is the title.** With nothing being typed the title says `[active/total] Page title — site`,
  for example `[2/3] Rust (programming language) — rust-lang.org`; a page whose title is empty shows the
  site alone, and a local file shows its file name in place of the site. The site is always the last thing
  the title says, so a page cannot make its title end with another site's name.
- **While a page loads** the title says `Loading <address> …`; you can keep using the window, and **Esc**
  stops the load and leaves you on the page you were on.
- **While you type an address** the title is the address editor: `Go to: example.com_  (Enter loads, Esc
  cancels)`. A match from your history or bookmarks is shown beside it with an arrow: `Go to: exam_  →
  https://example.com/one  — Example One`.
- **While you search the page** the title shows the search and its result: `find: rust (2/17)`.

Tabs have no visible strip; the `[active/total]` at the start of the title is the only permanent sign that
there is more than one, and every tab change prints a `tabs:` line to the terminal you started the browser
from (`[1*] Hacker News  [2] Rust` — the star is the tab you are looking at).

## Keyboard

### While typing an address

| Keys | What it does |
|---|---|
| Ctrl+L | Start typing an address; the current address is selected, so your first keystroke replaces it |
| Enter | Load what is in the address (or the match shown beside it — see "Finishing an address") |
| ↓ | Accept the match shown in the title, so that Enter loads it |
| Esc | Stop typing and go back to the page |
| Backspace | Delete the character before the cursor |
| Delete | Delete the character after the cursor |
| Ctrl+Backspace | Delete the word before the cursor |
| ← / → | Move the cursor one character |
| Ctrl+← / Ctrl+→ | Move the cursor one word (the parts between `/`, `.`, `-` and the like) |
| Home / End | Move the cursor to the start or the end |
| Ctrl+A | Select the whole address |
| Ctrl+V or Shift+Insert | Paste the first non-blank line of the clipboard |
| printable keys | Type |

Typing and pasting go in at the cursor. The title shows the cursor as `_` at the end of the address and as
`│` anywhere else. The same keys work in the find prompt (Ctrl+F). There is no mouse focus: the address lives in the
window title, which a click cannot reach.

### On a page

| Keys | What it does |
|---|---|
| Alt+Left / Alt+Right | Back / forward in this tab |
| Alt+Home | The page the browser opened with |
| Ctrl+R or F5 | Reload |
| Ctrl+= / Ctrl+- | Zoom in / out, 10% a step, from 25% to 500%; zoom belongs to the tab |
| Ctrl+0 | Zoom back to 100% |
| Ctrl+F | Search the page (see below) |
| Ctrl+A | Select all of the page's text |
| Ctrl+D | Bookmark the page |
| Ctrl+B | Show the bookmarks page |
| Ctrl+H | Show the history page |
| Ctrl+Shift+D | Switch the colour scheme (dark/light) for the rest of the run |
| Ctrl+Shift+S | Save a screenshot of the window to `~/Pictures/meowrust-<time>.png` |
| Ctrl+U | Show the page's source in a new tab |
| F1 | Show the help page (every key) |
| Tab / Shift+Tab | Move to the next / previous link or form field on the page |
| Enter, Space | Activate the focused link or button |
| Esc | Stop the page loading; leave find mode |

### Scrolling

These go to the page unless a text box on the page has the keyboard focus.

| Keys | What it does |
|---|---|
| Up / Down | Scroll one line (40 px) |
| Page Up / Page Down | Scroll 90% of the window |
| Space / Shift+Space | Page down / page up |
| Home / End | Top / bottom of the page |

There is no zoom with the mouse wheel; scrolling with the wheel is the window library's.

### Searching in a page (Ctrl+F)

Ctrl+F turns the title into `Find: [_]  (Enter finds, Esc leaves)`. Type the text and press Enter: the page
scrolls to the first match at or below the top of the window, selects it, and the title shows
`find: <text> (<n>/<total>)`. Press Enter again for the next match, in page order, wrapping to the first one.
Esc leaves, and the last match stays selected, so Ctrl+C copies it.

The search ignores case and skips text in scripts, styles and the page head. A match cannot run across two
pieces of differently styled text (`Hello <b>world</b>` does not contain `Hello world`).

### Tabs

| Keys | What it does |
|---|---|
| Ctrl+T | New tab (the start page), and type its address |
| Ctrl+W | Close the tab; closing the last one quits |
| Ctrl+Shift+T | Reopen the tab you closed last |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Ctrl+1 … Ctrl+9 | Go to tab 1 … 9 |

Middle-click or Ctrl+click a link to open it in a tab behind the current one (see below).

## Mouse

- **Left click a link**: open it in this tab.
- **Middle click, or Ctrl+left click, a link**: open it in a new tab behind this one.
- **The mouse's back and forward side buttons** (buttons 4 and 5): back and forward.
- **Wheel**: scroll the page.
- **Click a text box on a page and type**: works, and Enter in it submits the form.
- **Click a certificate or error page's links**: they are ordinary links (see "When a page will not load").

## Typing an address

What happens to what you type, in this order:

- `http://…`, `https://…` and `file:///…` are used as they are. `about:blank` gives a blank page, and
  `view-source:https://…` shows a page's source.
- A path that exists on your disk opens that file. A name that reads as a host (`example.com`: a dot,
  no space or slash) is still a host, so a file of that name needs an explicit `./` or absolute path
  (`./example.com`, `/home/you/page.html`).
- If what you typed has a space in it, an `@` in it, or a colon before a scheme-like word (`mailto:…`), it
  becomes a **web search**: `https://html.duckduckgo.com/html/?q=<your text>` (or the search address in your
  settings file, see "Settings").
- Otherwise it is treated as a host: `example.com` becomes `https://example.com/`, `localhost` and IP
  addresses become `http://…` (local servers rarely have certificates), and a single word with no dot —
  `rust` — becomes a web search.
- A scheme it does not know, like `ftp://host/`, is an error page.

### Finishing an address: the match in the title

While you type, the browser looks in your history and bookmarks and shows the best match beside the
address. **Enter does not always load it**, and this is deliberate: page titles and page addresses are
chosen by the page, so a hostile page must not be able to make Enter take you somewhere you did not type.

- Enter loads the match only when it is a **prefix of what you typed** — of its address or of its host name
  (`exam` matches `https://example.test/…`) — **and** the browser learned that address from you: you typed
  it before, or you bookmarked it.
- Any other match (a title match, a match in the middle of an address) is shown with `(↓ accepts, Esc
  cancels)`. Press **↓** to accept it; Enter then loads it. Any further typing cancels the acceptance.
- If you press Enter on a match you did not accept, you go exactly to what you typed.

## What the browser does with pages

- **HTML and CSS** are rendered by Blitz: the box model, flexbox, floats, margins, absolute positioning and
  overflow all work. It is not pixel-perfect like Chrome or Firefox; expect layouts to differ.
- **Images**: PNG, JPEG, GIF and WebP are displayed, and SVG through the renderer's own SVG support.
- **Text and other files.** A response that says it is text (`text/plain`, a `.txt`, a stylesheet) is shown as
  text in a monospaced view. Anything else that is neither HTML, XHTML nor an image — JSON, XML, PDF — is
  shown as text too, so a PDF or a JSON reply appears as its raw content rather than as a document or a page.
  A response with *no* content type falls back to the file name: images and `.txt`/`.md` by extension, and
  everything else is parsed as HTML.
- **JavaScript** is an embedded QuickJS engine: inline and external scripts run in document order before
  the first paint, and scripts a script adds run too. It has a DOM subset, events, timers,
  `requestAnimationFrame`, `fetch` and `XMLHttpRequest` (another site only when it allows the page, by CORS, and never with your
  cookies), `history.pushState`,
  `localStorage` and `sessionStorage` (per site, capped), `indexedDB` (per site, capped), `URL`, `matchMedia`,
  `getComputedStyle` (partial), `MutationObserver`, `IntersectionObserver`, `navigator`, background scripts
  (`Worker`, with `fetch` and `XMLHttpRequest` to their own site) and `<canvas>` 2D drawing (shapes, images,
  gradients and text). A script is cut off after 2 seconds, a page's
  scripts after 5 seconds in total, and a page's script memory is capped at 64 MiB.
- **Forms** work on `http` and `https` pages, with GET and POST (also `multipart/form-data`). On a local
  `file://` page a GET form works and a POST form shows a page saying why it was not sent. After a form has
  been submitted, Back, Forward and Reload show "This page was the result of a form submit" instead of
  sending it again.
- **Cookies** are kept per site, for the run: logging in works, and a site's cookies are sent back to that
  site only. Nothing is written to disk, so closing the browser logs you out.
- **Downloads**: clicking a link that leads to a file (a PDF, an archive) saves it in `~/Downloads` and
  shows a "Downloaded" page naming the file. A file a *page* starts by itself is never saved: the page names
  it and offers a link for you to click. Downloaded files are not recorded in history.
- **History, bookmarks and the session**: every page you successfully load goes into history (the last 500
  are shown by Ctrl+H), Ctrl+D bookmarks the page, and the tabs you have open are saved so a launch with no
  address reopens them. All of it lives in `~/.local/share/meowrust` (`history.tsv`, `bookmarks.tsv`,
  `session`) and is plain text.
- **The page cache** is in memory and lasts for the run, per site.
- **The colour scheme**: the desktop's dark/light setting is read at startup and pages that ask for
  `prefers-color-scheme` get it. Ctrl+Shift+D flips it.
- **Very deep markup** — more than 8 192 nested elements — is refused before it is rendered, with a page
  that says so; a page a script builds is held to the same limit.

### Settings

An optional plain-text file, `~/.config/meowrust/settings` (or under `$XDG_CONFIG_HOME`), read at start. One
`key = value` per line, `#` starts a comment; a bad line is reported in the terminal and ignored.

| Key | What it sets |
|---|---|
| `search` | The search address for what you type that is not an address (must be `https`, takes `q`) |
| `home` | The page Alt+Home goes to when the window opened without an address |
| `zoom` | The zoom new tabs open at and Ctrl+0 returns to (0.25 to 5.0) |
| `scheme` | `light`, `dark` or `auto` (ask the desktop) |

### When a page will not load

You get a page that names the address and the reason: server not found, could not connect, timed out, an
HTTP error status, too large, file unreadable, bad address. A failed load is not added to history, so
Alt+Left still takes you back to where you were.

If the reason is a **certificate** the site cannot prove is its own (expired, self-signed, wrong name), the
page also offers **Continue anyway** and **Go back**. "Continue anyway" accepts *that host's* certificate
for the rest of the run and loads the page; nothing is saved, so the next start forgets it.

## What does not work yet

Real gaps, roughly in the order you will meet them:

- **Heavy pages paint first, then run their scripts.** A page appears as soon as it is parsed and laid
  out; its JavaScript then runs on the next turn, up to 5 seconds per page, and a news site's scripts can
  hold the window for seconds after the page is on screen (F019).
- **A plain tab strip and no drawn address bar.** With two or more tabs a strip of their titles is drawn
  over the top of the page, and a click picks a tab; it has no close buttons and covers the top of the
  page. The address is typed in the title (no mouse, no cursor movement).
- **Not every page looks right.** Layout, fonts and CSS come from Blitz and are younger than the browsers
  you are used to.
- **JavaScript is a subset**: modules load only from the page's own site, `window.open` only opens a background
  tab when you click, mouse movement reaches the page at most about 60 times a second, and
  `fetch`/`XMLHttpRequest` reach another site only when it allows the page (CORS), without cookies, and a
  public page cannot reach your own machine or local network.
- **Nothing is kept on disk but history, bookmarks, the session and `localStorage`**: cookies and the page
  cache last for the run, so closing the browser logs you out and the next start downloads every page again.
- **Forms**: PUT and DELETE forms are dropped and a file input sends no file.
- **No printing**, no download manager or progress display.

## Reporting a bug

Open an issue at https://github.com/eulfn/meowrust. If issues are not enabled, send the same details to
whoever gave you the build. Please include:

1. The exact command you ran and the address or file you opened. For a page that crashes or looks wrong,
   the smallest HTML you can reduce it to is the most useful thing to attach.
2. Everything the program printed in the terminal. A failure is one `meow-shell: …` line; JavaScript errors
   are printed as `meow-js: …` lines and the page still draws.
3. Whether `./target/release/meow dump <address>` also fails. If it does, the problem is in downloading or
   parsing rather than in the window.
4. The commit you built (`git rev-parse --short HEAD`), your Linux distribution, and your graphics adapter if
   the window did not open.