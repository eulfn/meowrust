# F020: our engine beside Servo 0.9.0, on 52 sites

Date: 2026-12-22. Machine: the owner's laptop, Debian 13, 8 threads, 15 GB. Ours: a release build of `origin/staging`
5588e266. Servo: the released `servoshell` 0.9.0. Reference: the installed Brave with an empty profile.

Question: which engine gets the owner a browser for every day soonest: ours (Blitz, QuickJS, our DOM bindings), or
Servo, the only other whole engine written in Rust?

## 1. What the sites look like

52 sites, a new profile each, a picture 15 to 20 s after opening, judged by eye against Brave's.

| | looks right | parts missing | blank or broken |
|---|---|---|---|
| ours | 25 | 8 | 19 |
| Servo, honest name | 38 | 9 | 5 |

- Ours, broken: npr-text, old-reddit, crates-io, craigslist, google (search), duckduckgo, reddit, stackoverflow, imdb, x,
  instagram, facebook, youtube, youtube-video, twitch, discord-login, whatsapp-web, amazon, maps.
- Servo, broken: amazon (its page crashed in one run and was right in another), craigslist (not loaded in time, in Brave
  neither), stackoverflow (a human check, not answered), youtube-video (the page is right, the video does not play),
  discord-login (blank).
- Servo, parts missing: icons drawn with CSS masks are black squares (Wikipedia, ArchWiki, MDN, crates.io), GitHub's
  header is empty, Instagram's login runs over the right edge, X shows no posts, WhatsApp shows no QR code.

**The name.** `servoshell` calls itself `Servo/0.9.0 Firefox/153.0`. This browser never poses as another, so the row above
was made with `Mozilla/5.0 (X11; Linux x86_64) Servo/0.9.0 meowrust/0.1`: all 52 sites without a window, then the 15
doubtful ones again in one. Google, Facebook and Instagram answer that name with simpler pages, which work.

A first view only: nobody signed in, scrolled or stayed long.

## 2. What pages can call

Names Brave has on every element and we lack: 281. Servo lacks 69 of them, nearly all Chrome's own. Neither has
`MediaSource` (streamed video: YouTube), `RTCPeerConnection` or service workers. Servo has IndexedDB and
`IntersectionObserver` behind a switch, and Shadow DOM, WebAssembly, WebGL, web audio and streams, which we lack.

## 3. Speed, memory, crashes

| | ours | Servo |
|---|---|---|
| 20 million additions / 300 000 objects / 200 000 strings / 5000 elements, ms (two quiet runs) | 341-359 / 111-140 / 122-130 / 69-70 | 80-82 / 40-44 / 76-80 / 15-16 |
| memory of a page | 57 MB small, 169 MB long Wikipedia article | 190 MB small, 321 MB mean of 52, 966 MB most |
| crashes | none in 52 | 5 in 179 loads, 3 of them in the 7 with experimental features on |

## 4. By hand, in Servo's window

Typing, a form sent, Back with the form still filled in (ours loses it), a script's button and a link into a new tab work.
A WebM and an MP4 file play, with controls. A `<select>` menu did not appear on the one click tried. Cookies are written
when the browser closes: after a kill the last ones were gone.

## 5. Building on it

A program of 190 lines on the `servo` crate (966 packages; SpiderMonkey comes as a prebuilt library): 11 min 17 s from
nothing, at most 9.3 GB of memory, 139 MB stripped, 5 s to rebuild after a changed line. It shows a page.

The crate leaves these to the program around it and offers a call for each: tabs, address, history, dialogs, menus, file
pickers, permissions, zoom, clipboard, every request before it is sent (ad blocking), scripts added to pages (saved
passwords). It has **no download support**: nothing in it reads `Content-Disposition`.

`servoshell` itself is MPL-2.0 and not on crates.io. Its desktop part is about 6000 lines: egui window, tabs, address
row, dialogs, menus, pickers.

## 6. Other parts

- **Scripts** alone cannot be swapped into ours cheaply: 8000 lines of bindings are written for QuickJS, and the missing
  names are the DOM's, not the language's.
- **WebKitGTK** would show nearly every site and play YouTube, but it is C++: not a Rust browser. Not measured. It is the way
  out if Servo stalls.

Not measured: signed-in pages, sound, hours of use, a page built to attack the browser. Servo's makers promise nothing
about security, and its interface changes about monthly.
