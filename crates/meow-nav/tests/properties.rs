//! The address bar's two ranges (D71): what `parse_entry` may answer for *any* string, and where
//! `History` may leave its position over *any* sequence of pushes and moves. `tests/history.rs` holds the
//! examples; this file holds the properties, so a reading that only fails on the ten-thousandth input
//! fails a test instead of a window.

use meow_nav::{EntryError, History, Reached, parse_entry, search_url};
use proptest::prelude::*;
use std::path::{Path, PathBuf};
use url::Url;

/// An empty directory for the `cwd` argument, one per test function so the tests cannot share files.
struct Cwd(PathBuf);

impl Cwd {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("meow-nav-properties-{}-{name}", std::process::id()));
        // A crashed earlier run of this pid cannot leave files behind: start from nothing.
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        Self(std::fs::canonicalize(&dir).expect("canonical temp dir"))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Cwd {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Shapes worth more than their share of cases: one per branch of `parse_entry`, plus the strings that
/// used to be misread (`node.js` as a host, `foo:80` as a scheme, an IDN, a NUL).
const AWKWARD: &[&str] = &[
    "",
    " ",
    "\t\n ",
    "http://",
    "https://",
    "file://",
    "file:///",
    "file:///etc/hosts",
    "FILE:///etc/hosts",
    "HTTP://EXAMPLE.COM",
    "about:blank",
    "About:Blank",
    "about:config",
    "http:x",
    "https:x",
    "localhost",
    "localhost:",
    "localhost:99999999999999999999",
    "127.0.0.1",
    "0",
    "0x7f000001",
    "[::1]",
    "[::1]:8000",
    "[::1",
    "münchen.de",
    "例え.テスト",
    "xn--mnchen-3ya.de",
    "example.com",
    "example.com:80/x",
    "example.com.",
    "node.js",
    "intranet",
    "foo:80",
    "mailto:a@b.com",
    "javascript:alert(1)",
    "data:text/html,<b>x",
    "user@example.com",
    "a b",
    "a@b",
    "..",
    ".",
    "//",
    "///",
    "\\\\server\\share",
    "a\u{0}b.com",
    "\u{0}",
    "\u{7f}",
    "\u{202e}abc",
    "https://user:pass@host:8080/p?q#f",
    "http://%zz/",
    "ftp://x.example/",
    "gopher://x.example/",
    "https://a..b/",
    "h\u{0}ttp://x",
    "https://例え.テスト/パス?q=1#frag",
];

/// Random input for `parse_entry`: arbitrary strings, long ones, long repeats of one shape, and the
/// awkward list above. `any::<String>()` reaches every Unicode scalar value and control characters.
fn text() -> impl Strategy<Value = String> {
    prop_oneof![
        5 => any::<String>(),
        3 => prop::collection::vec(any::<char>(), 0..2048).prop_map(String::from_iter),
        2 => (
            prop::sample::select(vec!["http://example.com/", "a", "é", "[::1]", "\u{0}", "a:b", "%"]),
            0..2000usize,
        )
            .prop_map(|(chunk, n)| chunk.repeat(n)),
        4 => prop::sample::select(AWKWARD.to_vec()).prop_map(str::to_owned),
    ]
}

/// A typed `http(s)` URL: the scheme as the address bar would see it, with random white space around it
/// (the entry is trimmed). Only text the URL parser accepts is generated.
fn typed_http_url() -> impl Strategy<Value = String> {
    let url = prop::string::string_regex(
        "https?://[a-z0-9]{1,8}\\.(com|test|example|de|io|uk)(:[0-9]{1,4})?(/[a-z0-9._~%=&-]{0,16})*(\\?[a-z0-9=&%_-]{0,12})?(#[a-z0-9_-]{0,8})?",
    )
    .expect("the URL regex is one proptest can generate");
    (url, "\\s{0,3}").prop_map(|(url, pad)| format!("{pad}{url}{pad}"))
}

/// A file name that can be created in the `cwd` — no separator, no NUL, already trimmed, and not one
/// that reads as a host (D159), because such an entry is a host even when the file exists; `history.rs`
/// covers that case. `parse_entry` trims its input.
fn file_name() -> impl Strategy<Value = String> {
    "[a-zA-Z0-9_.:@+! -]{1,24}".prop_filter("a creatable, already-trimmed non-host name", |s| {
        s.trim() == s
            && s != "."
            && s != ".."
            && !s.eq_ignore_ascii_case("about:blank")
            && !(s.contains('.')
                && !s.chars().any(char::is_whitespace)
                && !s.contains('/')
                && !s.contains('\\')
                && !s.starts_with('.')
                && !s.starts_with('~'))
    })
}

proptest! {
    /// `parse_entry` answers, whatever it is handed: no panic, `Empty` exactly for input that is white
    /// space only, a `BadUrl` that never echoes a password, and otherwise a URL.
    #[test]
    fn parse_entry_answers_every_string(input in text()) {
        let cwd = Cwd::new("answers");
        let trimmed = input.trim();
        match parse_entry(&input, cwd.path()) {
            Ok(_) => prop_assert!(!trimmed.is_empty(), "{input:?} is white space only"),
            Err(EntryError::Empty) => prop_assert!(trimmed.is_empty(), "{input:?} answered Empty"),
            Err(EntryError::BadUrl(s)) => {
                // The refusal names the entry so the error page can show it, but a password is never
                // echoed: the password of a text that parses as a URL must not appear in it. A text
                // with no `@` has no userinfo to hide, so it keeps its exact form.
                if !trimmed.contains('@') {
                    prop_assert_eq!(
                        &s,
                        trimmed,
                        "the refusal of {:?} lost its exact form",
                        input
                    );
                }
                if let Ok(url) = Url::parse(trimmed)
                    && let Some(password) = url.password()
                    && !password.is_empty()
                {
                    prop_assert!(
                        !s.contains(password),
                        "the refusal {:?} echoed the password of {:?}",
                        s,
                        trimmed
                    );
                }
            }
        }
    }

    /// Whatever comes back is something this browser can load: `http`, `https`, `file`, `about:blank`,
    /// a `data:` document, or the search page. Anywhere on the search host must be the search URL for
    /// this very input.
    #[test]
    fn a_parsed_entry_is_a_url_the_shell_can_load(input in text()) {
        let cwd = Cwd::new("loadable");
        let Ok(url) = parse_entry(&input, cwd.path()) else { return Ok(()) };
        let scheme = url.scheme();
        prop_assert!(
            matches!(scheme, "http" | "https" | "file" | "about" | "data"),
            "{:?} -> {} (scheme {:?})",
            input,
            url,
            scheme
        );
        if scheme == "about" {
            prop_assert_eq!(url.as_str(), "about:blank", "only the blank page exists");
        }
        if url.host_str() == Some("html.duckduckgo.com") {
            prop_assert_eq!(url, search_url(input.trim()), "{:?}", input);
        }
    }

    /// A typed `http(s)` URL is taken as written: the text of the URL gives that URL back, white space
    /// around it and all.
    #[test]
    fn a_typed_http_url_round_trips(input in typed_http_url()) {
        let cwd = Cwd::new("round-trip");
        let text = input.trim();
        let typed = Url::parse(text).expect("the strategy only generates text that parses");
        prop_assert!(matches!(typed.scheme(), "http" | "https"), "{text}");
        let parsed = parse_entry(&input, cwd.path()).expect("an explicit http(s) URL is never rejected");
        prop_assert_eq!(parsed, typed);
    }

    /// A cwd file whose name does not read as a host beats the scheme and search readings of the same
    /// text; a host-like name is a host even when the file exists (D159), covered in `history.rs`.
    #[test]
    fn an_existing_file_in_cwd_becomes_a_file_url(name in file_name()) {
        let cwd = Cwd::new("path");
        let path = cwd.path().join(&name);
        std::fs::write(&path, "x").expect("write the probe file");
        let got = parse_entry(&name, cwd.path());
        std::fs::remove_file(&path).expect("remove the probe file");
        prop_assert_eq!(got, Ok(Url::from_file_path(&path).expect("an absolute path")));
    }
}

/// A value the address bar pastes in by accident: megabytes of one repeated shape, which is where a
/// quadratic or a recursion limit shows up as a hang or a panic rather than as a wrong answer.
#[test]
fn parse_entry_survives_megabyte_inputs() {
    let cwd = Cwd::new("huge");
    let shapes: &[(&str, usize)] = &[
        ("a", 1 << 20),
        ("http://", 1 << 16),
        ("é", 1 << 15),
        ("\u{0}", 1 << 16),
        ("[", 1 << 16),
        ("%", 1 << 16),
    ];
    for (chunk, bytes) in shapes {
        let huge = chunk.repeat(bytes / chunk.len());
        match parse_entry(&huge, cwd.path()) {
            Ok(url) => assert!(
                matches!(url.scheme(), "http" | "https" | "file" | "about" | "data"),
                "{chunk:?} x {bytes} -> {} (scheme {:?})",
                url,
                url.scheme()
            ),
            Err(e) => assert!(
                matches!(e, EntryError::BadUrl(_)),
                "{chunk:?} x {bytes} -> {e:?}"
            ),
        }
    }
}

/// One step the shell performs on the stack: a navigation (a typed address, a link or a form POST) or a
/// Back/Forward/Reload. Only five pages exist per case, so re-visits — where the replace rule lives —
/// happen often.
#[derive(Debug, Clone)]
enum Op {
    Get(u8),
    Post(u8),
    Back,
    Forward,
    Reload,
}

fn page(n: u8) -> Url {
    Url::parse(&format!("https://page{n}.test/{n}")).expect("a literal URL")
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (0..5u8).prop_map(Op::Get),
        2 => (0..5u8).prop_map(Op::Post),
        2 => Just(Op::Back),
        2 => Just(Op::Forward),
        1 => Just(Op::Reload),
    ]
}

/// Applies one step, ignoring what it returned.
fn apply(h: &mut History, op: &Op) {
    match *op {
        Op::Get(n) => h.push(page(n)),
        Op::Post(n) => h.push_post(page(n)),
        Op::Back => {
            let _ = h.back();
        }
        Op::Forward => {
            let _ = h.forward();
        }
        Op::Reload => {
            let _ = h.reload();
        }
    }
}

/// Every entry, oldest first, and the index the stack is on; the position is left where it was. The
/// walk is the only view of the list the public API offers, so the properties read the stack through it.
fn snapshot(h: &mut History) -> (Vec<(Url, Reached)>, usize) {
    if h.current().is_none() {
        return (Vec::new(), 0);
    }
    let mut behind = vec![(h.current().expect("an entry").clone(), h.reached())];
    let mut pos = 0;
    while h.back().is_some() {
        pos += 1;
        behind.push((h.current().expect("an entry").clone(), h.reached()));
    }
    behind.reverse();
    // The entries behind the position are collected; step back up to it, then collect what is ahead,
    // which is where the walk re-reads the entries it already has if it starts from the oldest one.
    let mut all = behind;
    for _ in 0..pos {
        assert!(
            h.forward().is_some(),
            "the walk back to the position can return"
        );
    }
    while h.forward().is_some() {
        all.push((h.current().expect("an entry").clone(), h.reached()));
    }
    let mut at = all.len() - 1;
    while at > pos {
        assert!(
            h.back().is_some(),
            "the walk back to the position found an end"
        );
        at -= 1;
    }
    assert_eq!(h.current(), Some(&all[pos].0), "the position was restored");
    (all, pos)
}

/// The stack `push` and `back`/`forward` are documented to keep, written out independently of the
/// implementation so the properties can compare the two: a push drops what was ahead, and a push of the
/// entry the position is on, reached the same way, is that entry.
#[derive(Debug, Default)]
struct Model {
    entries: Vec<(Url, Reached)>,
    pos: usize,
}

impl Model {
    fn push(&mut self, url: Url, reached: Reached) {
        self.entries.truncate(self.pos + 1);
        if self.entries.get(self.pos) == Some(&(url.clone(), reached)) {
            return;
        }
        self.entries.push((url, reached));
        self.pos = self.entries.len() - 1;
    }

    fn back(&mut self) -> Option<Url> {
        if self.entries.is_empty() || self.pos == 0 {
            return None;
        }
        self.pos -= 1;
        Some(self.entries[self.pos].0.clone())
    }

    fn forward(&mut self) -> Option<Url> {
        if self.pos + 1 >= self.entries.len() {
            return None;
        }
        self.pos += 1;
        Some(self.entries[self.pos].0.clone())
    }

    fn current(&self) -> Option<Url> {
        self.entries.get(self.pos).map(|(url, _)| url.clone())
    }

    /// The URL to load again; the position does not move.
    fn reload(&self) -> Option<Url> {
        self.current()
    }

    fn reached(&self) -> Reached {
        self.entries
            .get(self.pos)
            .map(|(_, r)| *r)
            .unwrap_or_default()
    }
}

proptest! {
    /// Over any sequence of steps the stack holds exactly what the model holds, and the position stays
    /// inside the list.
    #[test]
    fn history_over_random_steps(ops in prop::collection::vec(op(), 0..48)) {
        let mut h = History::new();
        let mut m = Model::default();
        for (i, step) in ops.iter().enumerate() {
            let (was, was_at) = snapshot(&mut h);
            match *step {
                Op::Get(n) => {
                    h.push(page(n));
                    m.push(page(n), Reached::Get);
                }
                Op::Post(n) => {
                    h.push_post(page(n));
                    m.push(page(n), Reached::Post);
                }
                Op::Back => prop_assert_eq!(h.back().cloned(), m.back(), "Back at step {} of {:?}", i, ops),
                Op::Forward => prop_assert_eq!(h.forward().cloned(), m.forward(), "Forward at step {} of {:?}", i, ops),
                Op::Reload => prop_assert_eq!(h.reload().cloned(), m.reload(), "Reload at step {} of {:?}", i, ops),
            }
            let (now, at) = snapshot(&mut h);
            prop_assert_eq!(&now, &m.entries, "entries at step {} of {:?}", i, ops);
            prop_assert_eq!(at, m.pos, "position at step {} of {:?}", i, ops);
            prop_assert_eq!(h.reached(), m.reached(), "how the entry was reached");
            if let Op::Get(n) | Op::Post(n) = step {
                // A navigation drops what was ahead of the position and lands on the entry it wrote;
                // a re-visit of the entry the position is on (reached the same way) writes nothing.
                let url = page(*n);
                let reached = match step {
                    Op::Post(_) => Reached::Post,
                    _ => Reached::Get,
                };
                let prefix = if was.is_empty() {
                    Vec::new()
                } else {
                    was[..=was_at].to_vec()
                };
                prop_assert_eq!(at + 1, now.len(), "nothing is ahead after a push");
                if was.get(was_at) == Some(&(url.clone(), reached)) {
                    prop_assert_eq!(now, prefix, "a re-visit adds nothing and drops what was ahead");
                    prop_assert_eq!(at, was_at, "… and leaves the position alone");
                } else {
                    let mut want = prefix;
                    want.push((url, reached));
                    prop_assert_eq!(at + 1, want.len(), "the position lands on the entry just written");
                    prop_assert_eq!(now, want, "one entry is added, what was ahead is dropped");
                }
            }
        }
    }

    /// Back and Forward are neighbours: a Back lands on the entry one place up the list and a Forward
    /// one place down, a move that went nowhere names the end it is at, the pair is its own inverse, and
    /// Reload never moves.
    #[test]
    fn back_forward_and_reload_move_exactly_as_far_as_they_say(ops in prop::collection::vec(op(), 0..32)) {
        let mut h = History::new();
        for step in &ops {
            let was = snapshot(&mut h);
            let here = was.0.get(was.1).map(|(url, _)| url.clone());
            match *step {
                Op::Get(n) => h.push(page(n)),
                Op::Post(n) => h.push_post(page(n)),
                Op::Back => {
                    let up = was.1.checked_sub(1);
                    let want = up.map(|i| was.0[i].0.clone());
                    prop_assert_eq!(h.back().cloned(), want, "Back lands one entry up the list");
                    if up.is_some() {
                        prop_assert_eq!(h.forward().cloned(), here, "and one Forward comes back to it");
                    }
                    prop_assert_eq!(snapshot(&mut h), was, "the pair left the stack where it was");
                }
                Op::Forward => {
                    let down = was.1 + 1;
                    let want = was.0.get(down).map(|(url, _)| url.clone());
                    prop_assert_eq!(h.forward().cloned(), want, "Forward lands one entry down the list");
                    if down < was.0.len() {
                        prop_assert_eq!(h.back().cloned(), here, "and one Back comes back to it");
                    }
                    prop_assert_eq!(snapshot(&mut h), was, "the pair left the stack where it was");
                }
                Op::Reload => {
                    let _ = h.reload();
                    prop_assert_eq!(snapshot(&mut h), was, "Reload does not move");
                }
            }
        }
    }

    /// Somewhere in the middle of the stack, a push of the entry the position is on is not a second
    /// entry (and still drops what was ahead); the same URL reached the other way is a new entry.
    #[test]
    fn pushing_the_entry_the_position_is_on_is_not_a_second_entry(ops in prop::collection::vec(op(), 0..24)) {
        let mut h = History::new();
        for step in &ops {
            apply(&mut h, step);
        }
        let (before, pos) = snapshot(&mut h);
        let Some((url, reached)) = before.get(pos).cloned() else { return Ok(()) };

        match reached {
            Reached::Get => h.push(url.clone()),
            Reached::Post => h.push_post(url.clone()),
        }
        prop_assert_eq!(snapshot(&mut h), (before[..=pos].to_vec(), pos), "the same entry, the same route");

        match reached {
            Reached::Get => h.push_post(url.clone()),
            Reached::Post => h.push(url),
        }
        let (after, at) = snapshot(&mut h);
        prop_assert_eq!(after.len(), pos + 2, "the other route is a new entry");
        prop_assert_eq!(at, pos + 1, "and the position lands on it");
    }
}
