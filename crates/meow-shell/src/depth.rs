//! How deeply a document may nest, and how many nodes it may have (S10, B3; T1, T2).
//!
//! Building, styling and laying out a tree are recursive per level — in blitz, stylo and taffy, not in
//! our code — so a page nested tens of thousands of elements deep runs out of stack however large the
//! stack is. The window thread already has 256 MiB (`main.rs`), which moved the abort from about 450
//! levels (an 8 MiB stack) into the tens of thousands but not out of reach: measured on this build
//! (debug, 256 MiB, the same work the window does — parse, style, layout, two resolves), 12 000 nested
//! `<div>` complete (about 108 s) and 20 000 abort with "has overflowed its stack".
//!
//! **The guard is a measurement, not a prediction** (T2). Three times a markup-only model of the parser was
//! bypassed by a pattern nobody had modelled — `<div/>`, then the table levels the parser inserts, then
//! active-formatting reconstruction — so the decision is taken from the tree the parser actually built:
//! [`measure`] walks the DOM iteratively, right after the parse and before the first style or layout pass,
//! and `build_page` refuses past [`MAX_DEPTH`] levels or [`MAX_NODES`] nodes. The walk is iterative on
//! purpose: the recursion it is there to prevent would otherwise be in the guard itself.
//!
//! [`scan`] remains as a cheap early exit in front of the parse, for the two things it can still do well:
//! refuse absurd markup without paying for the parse, and refuse it before the parse allocates. Its depth is
//! the deepest the open-element stack gets: every start tag that is not void pushes one — `/>` included,
//! because HTML ignores that slash and opens the element — and an end tag closes the nearest open element of
//! its name, or is ignored when there is none (`</body>` and `</html>` among them: the parser keeps those
//! open), so an unmatched `</i>`, the tokenizer-dropped `</>`, and a `</div>` inside a raw-text element can
//! never lower the count. A generic end tag stops at a *special*
//! element on the way up, as the parser's own rule does: `<kbd><div></kbd>` leaves both open, so the ignored
//! `</kbd>` cannot lower the count either. A formatting element (`<b>`, `<i>`, `<a>`,
//! …) closed while another element is still open above it comes back one level down instead, because the
//! parser's adoption agency reinvents it there. In a table, a `<td>` or `<th>` pushes the `<tbody>` and
//! `<tr>` the parser inserts around it, and a `<tr>` pushes its `<tbody>` (R3). Nothing inside `<script>`,
//! `<style>`, `<textarea>`, `<title>`, `<xmp>`, `<iframe>`, `<noembed>`, `<noframes>` or `<plaintext>` is
//! counted (there it is text, not an element). A `<p>` or block start tag closes an open `<p>` in
//! button scope through any elements above it, as the parser does, so `<span><p>a<p>b</span>` stays
//! shallow. It over-counts where the parser implies or reparents (a formatting element above an open
//! `<p>` keeps its old level), in a cell outside any table, and where foreign content
//! honours `/>`, which is the safe direction. A `<form>` is left out of that list on purpose: html5ever
//! ignores it, without closing the `<p>`, while another form is open, so the scan must keep the `<p>`
//! open and count the `form` over it. A script that builds a deep DOM is a different path: `meow-js`
//! refuses an insertion past [`MAX_DEPTH`] + [`IMPLIED`] (D107), and `measure` re-checks after scripts run.
//!
//! The scan also bounds the *elements the parse can create* (T2): one per start tag, plus, for a formatting
//! start tag, one per element in the active-formatting list it would reopen. `<div><b>…</b></div>` leaves
//! the `<b>`s in that list, so the next `<b>` reopens all of them — O(N²) nodes from O(N) bytes. The bound
//! over-counts (the list is only ever shrunk on a matching end tag or a marker) and is all a scan can do:
//! it refuses before the parser allocates. The real count comes from [`measure`] afterwards.
//!
//! It counts attributes too, for the parser's own cost: html5ever compares each attribute with every earlier
//! one of its tag, so 100 000 of them in one tag took 5.5 s and four times as many sixteen times that. A tag
//! past [`MAX_ATTRIBUTES`] is refused. A repeated `<html>` or `<body>` is merged into the first one, which reads all
//! the attributes that one has by then, so each pays for them in the element bound.
//!
//! The scan is linear in the page size and stops at either cap. It walks the bytes once, and a raw-text
//! element's end tag is found by an in-place ASCII-case-insensitive search (before that search stopped
//! copying the rest of the document, 1 MiB of `<title></title>` took 337 s to scan). The stack position of
//! every open name and of every open `<table>` is kept, so an end tag — matched or ignored — costs one
//! lookup and a comparison, and cannot make the scan walk the stack (R2, T1: 1 MiB of end tags ignored
//! behind an open table cost 52 s before, and 1 MiB of unmatched ones 53 s).

use blitz_dom::{BaseDocument, NodeId};

/// f0dc329 review 1: the text cap bounds what layout costs. Text under these elements is not laid
/// out — inline script or JSON state, CSS, template contents, the fallback copy — so counting it
/// refuses a page whose rendered text is small. `page_config`'s own UA sheet `!important`s their
/// `display: none`, so an author rule cannot make this exemption false (efc3ebc review 1).
fn is_non_rendered_text(doc: &BaseDocument, id: NodeId) -> bool {
    let Some(parent) = doc.get_node(id).and_then(|node| node.parent) else {
        return false;
    };
    let Some(parent) = doc.get_node(parent) else {
        return false;
    };
    parent
        .data
        .is_element_with_tag_name(&blitz_dom::local_name!("script"))
        || parent
            .data
            .is_element_with_tag_name(&blitz_dom::local_name!("style"))
        || parent
            .data
            .is_element_with_tag_name(&blitz_dom::local_name!("template"))
        || parent
            .data
            .is_element_with_tag_name(&blitz_dom::local_name!("noscript"))
}

/// The deepest markup nesting the shell parses. Between the two measurements above with room on both
/// sides, and far above anything a page has a reason to build (browsers stop nested markup at 512).
pub const MAX_DEPTH: usize = 8192;

/// The most nodes a page may build. `bbc.com/news` is about 30 000 and a long article about 50 000; the
/// scripting budget stops a page at 200 000 nodes it creates itself (`meow-js`'s `DOM_NODES`), and this is
/// the markup's own ceiling — a page past it is refused rather than handed to style and layout.
pub const MAX_NODES: usize = 1_000_000;

/// The most attributes one tag may carry. No page writes near this many; at the limit, 32 MiB of such tags is
/// some 3 billion compares in the parser.
pub const MAX_ATTRIBUTES: usize = 1024;

/// What [`nesting_depth`] answers once it has seen more than [`MAX_DEPTH`] levels: it stops there, so a
/// deeper page gets this rather than its exact depth. [`refusal`] says "more than the limit" for it, since
/// the exact number is what walking the rest of a 32 MiB page would cost.
pub const TOO_DEEP: usize = MAX_DEPTH + 1;

/// Elements that never open a nesting level.
const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Elements whose content is text to the tokenizer, so tags inside them count for nothing.
const RAW_TEXT: [&str; 9] = [
    "script",
    "style",
    "textarea",
    "title",
    "xmp",
    "iframe",
    "noembed",
    "noframes",
    "plaintext",
];

/// The elements the parser keeps in its list of active formatting elements. Closing one of these when it
/// is not the innermost open element runs the adoption agency, which puts a fresh copy of it inside the
/// element above — so that level comes straight back and the markup can nest without nesting (S10).
const FORMATTING: [&str; 14] = [
    "a", "b", "big", "code", "em", "font", "i", "nobr", "s", "small", "strike", "strong", "tt", "u",
];

/// html5ever's `special_tag` set: the parser's generic end-tag rule stops at the first of these it meets
/// while looking for the element an end tag names, and ignores the tag from there on. `<kbd><div></kbd>`
/// repeated therefore nests two levels per repetition — the `</kbd>` never closes through the `<div>` —
/// which is what the scan has to count too. `<select>` is in here, not only `<table>`.
const SPECIAL: [&str; 82] = [
    "address",
    "applet",
    "area",
    "article",
    "aside",
    "base",
    "basefont",
    "bgsound",
    "blockquote",
    "body",
    "br",
    "button",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dir",
    "div",
    "dl",
    "dt",
    "embed",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "frame",
    "frameset",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hgroup",
    "hr",
    "html",
    "iframe",
    "img",
    "input",
    "isindex",
    "li",
    "link",
    "listing",
    "main",
    "marquee",
    "menu",
    "meta",
    "nav",
    "noembed",
    "noframes",
    "noscript",
    "object",
    "ol",
    "p",
    "param",
    "plaintext",
    "pre",
    "script",
    "section",
    "select",
    "source",
    "style",
    "summary",
    "table",
    "tbody",
    "td",
    "template",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
    "wbr",
    "xmp",
];

/// Table cells: in table mode the parser inserts `<tbody><tr>` around one (R3); inside a template's
/// contents the in-template mode inserts the cell alone and the next cell closes it.
const CELLS: [&str; 2] = ["td", "th"];

/// The table sections a row can be inserted into directly.
const ROWS: [&str; 3] = ["tbody", "thead", "tfoot"];

/// End tags the parser honours even when a special element sits between the tag and its element: the
/// elements with an end-tag rule of their own (the block list, the table's own names and the formatting
/// elements, which go through the adoption agency). Everything else is the generic rule, which stops at a
/// special — `</kbd>` behind a `<table>` is ignored — and honouring those is how `<kbd><table></kbd>`
/// repeated nests without the count moving (`webkit01.dat#37`). Erring towards omission here over-counts,
/// which is the safe direction.
const CLOSES_PAST_TABLE: [&str; 60] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "button",
    "caption",
    "center",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hgroup",
    "li",
    "listing",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "pre",
    "search",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
    "a",
    "b",
    "big",
    "code",
    "em",
    "font",
    "i",
    "nobr",
    "s",
    "small",
    "strike",
    "strong",
    "tt",
    "u",
];

/// Start tags that close an open `<p>` in button scope (html5ever's in-body rule): the block
/// elements, headings, `pre`/`listing`, the list items, and raw-text `xmp`/`plaintext`. `form` is
/// left out: html5ever ignores it, without closing the `<p>`, while another form is open, so counting
/// it would pop a `<p>` the parser keeps and hide the depth behind the model. `<table>` closes a `<p>`
/// only outside quirks mode, which this scan does not track, so it is left out and over-counts; `<hr>`
/// is void and never reaches [`push_start`]. The depth scan tests walk it, so a closer the parser can
/// ignore shows up as an under-count instead of a hidden depth.
pub const CLOSES_P: [&str; 38] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "center",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "header",
    "hgroup",
    "main",
    "menu",
    "nav",
    "ol",
    "p",
    "search",
    "section",
    "summary",
    "ul",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "pre",
    "listing",
    "li",
    "dd",
    "dt",
    "plaintext",
    "xmp",
];

/// Foreign content: inside `<svg>` or `<math>` a `<title>` is an element, not raw text (R3).
const FOREIGN_ROOTS: [&str; 2] = ["svg", "math"];

/// Elements that clear the parser's list of active formatting elements, which is where its reconstruction
/// of `<b>`, `<a>` and the rest stops (T2).
const MARKERS: [&str; 7] = [
    "applet", "object", "marquee", "template", "td", "th", "caption",
];

/// Is `name` one of `set`'s names, ASCII-case-insensitively (the tokenizer's own comparison)?
fn named(set: &[&str], name: &[u8]) -> bool {
    set.iter()
        .any(|member| name.eq_ignore_ascii_case(member.as_bytes()))
}

/// The elements still open, as the names the markup gave them, with the bookkeeping that keeps an
/// unmatched end tag cheap and the table levels right.
struct Open<'a> {
    /// The open elements, innermost last.
    names: Vec<&'a [u8]>,
    /// The stack positions of each ASCII-lowercased open name, so "is this name open, and where" is one
    /// lookup and an end tag never walks the stack (R2, T1).
    positions: std::collections::HashMap<Vec<u8>, Vec<usize>>,
    /// The stack positions of the open `<table>` elements, so "is there a table above the match" is a
    /// comparison rather than a walk (T1).
    tables: Vec<usize>,
    /// The stack positions of the open special elements, for the parser's generic end-tag stop: an end
    /// tag whose element sits below the innermost of these is ignored. A comparison, not a walk (R2, T1).
    special: Vec<usize>,
    /// How many `<svg>`/`<math>` elements are open: raw text is HTML's, not their content model.
    foreign: usize,
    /// Reused by [`Open::fold`], so a scan allocates once per distinct name, not once per tag.
    key: Vec<u8>,
}

impl<'a> Open<'a> {
    fn new() -> Self {
        Self {
            names: Vec::new(),
            positions: std::collections::HashMap::new(),
            tables: Vec::new(),
            special: Vec::new(),
            foreign: 0,
            key: Vec::new(),
        }
    }

    fn depth(&self) -> usize {
        self.names.len()
    }

    /// `name` folded to ASCII lowercase, in `self.key` (the map's own key type, borrowed).
    fn fold(&mut self, name: &[u8]) {
        self.key.clear();
        self.key.extend(name.iter().map(u8::to_ascii_lowercase));
    }

    /// The stack position of the innermost open element called `name`, if any: one hash lookup and the
    /// top of that name's position stack.
    fn last_index(&mut self, name: &[u8]) -> Option<usize> {
        self.fold(name);
        self.positions
            .get(&self.key[..])
            .and_then(|stack| stack.last().copied())
    }

    /// Whether an open `name` sits in the scope bounded by html5ever's default HTML boundaries plus
    /// `extra`: open, and above every open boundary. One hash lookup per boundary, so O(1).
    fn in_scope(&mut self, name: &[u8], extra: &[&[u8]]) -> bool {
        const BOUNDARIES: [&[u8]; 10] = [
            b"applet",
            b"caption",
            b"html",
            b"marquee",
            b"object",
            b"select",
            b"table",
            b"td",
            b"template",
            b"th",
        ];
        let Some(at) = self.last_index(name) else {
            return false;
        };
        BOUNDARIES
            .iter()
            .chain(extra.iter())
            .all(|boundary| self.last_index(boundary).is_none_or(|b| b <= at))
    }

    /// Whether an open `name` is in html5ever's default scope: open, and above every open scope boundary
    /// (V1b). The boundaries are the default scope's HTML ones; the foreign ones need `foreign > 0`, and the
    /// callers that ask only do so with none open.
    fn in_default_scope(&mut self, name: &[u8]) -> bool {
        self.in_scope(name, &[])
    }

    /// Whether an open `name` is in html5ever's button scope: the default scope plus `<button>` as
    /// the only extra boundary. One more lookup, so still O(1).
    fn in_button_scope(&mut self, name: &[u8]) -> bool {
        self.in_scope(name, &[b"button" as &[u8]])
    }

    /// Whether any element named in `set` is open above stack position `at`.
    fn any_above(&mut self, set: &[&str], at: usize) -> bool {
        set.iter()
            .any(|name| self.last_index(name.as_bytes()).is_some_and(|i| i > at))
    }

    fn push(&mut self, name: &'a [u8]) {
        self.fold(name);
        let index = self.names.len();
        match self.positions.get_mut(&self.key[..]) {
            Some(stack) => stack.push(index),
            None => {
                let key = self.key.clone();
                self.positions.insert(key, vec![index]);
            }
        }
        if named(&["table"], name) {
            self.tables.push(index);
        }
        if named(&SPECIAL, name) {
            self.special.push(index);
        }
        if named(&FOREIGN_ROOTS, name) {
            self.foreign += 1;
        }
        self.names.push(name);
    }

    /// Closes the innermost open element, whatever it is.
    fn pop(&mut self) -> Option<&'a [u8]> {
        let gone = self.names.pop()?;
        self.fold(gone);
        if let Some(stack) = self.positions.get_mut(&self.key[..]) {
            stack.pop();
        }
        if named(&["table"], gone) {
            self.tables.pop();
        }
        if named(&SPECIAL, gone) {
            self.special.pop();
        }
        if named(&FOREIGN_ROOTS, gone) {
            self.foreign -= 1;
        }
        Some(gone)
    }

    /// Closes the nearest open element called `name`. `None` when no such element is open (the cheap case
    /// an unmatched end tag takes); otherwise whether a fresh copy has to go back on the stack, which is
    /// the parser's adoption agency reinventing a formatting element it closed from underneath.
    fn close(&mut self, name: &[u8]) -> Option<bool> {
        let opened = self.last_index(name)?;
        // The parser's generic end-tag rule stops at a special element: an end tag whose element sits below
        // an open `<table>`, `<select>`, `<p>` or any other special is ignored unless it has a rule of its
        // own, and counting it as closed both loses the levels the parser keeps (`<kbd><div></kbd>`) and
        // lets `<kbd><table></kbd>` repeat without the count moving. The end tags with a rule of their own
        // still close through one, which errs towards over-counting. Both halves are O(1) — the match's
        // index and the innermost special's — so a page cannot make an ignored end tag walk the stack (T1).
        // `Some(false)` says "ignored": no pop, no push.
        if !named(&CLOSES_PAST_TABLE, name)
            && self.special.last().is_some_and(|special| *special > opened)
        {
            return Some(false);
        }
        let reinvented = opened + 1 < self.names.len() && named(&FORMATTING, name);
        self.pop_through(opened);
        Some(reinvented)
    }

    /// Closes the element at stack position `at` and everything above it.
    fn pop_through(&mut self, at: usize) {
        while self.names.len() > at {
            self.pop();
        }
    }

    fn top_is(&self, set: &[&str]) -> bool {
        self.names.last().is_some_and(|top| named(set, top))
    }
}

/// A start tag as the parser sees it: the element itself, plus the levels it inserts around it in a table.
/// In "in table" mode a `<td>` or `<th>` makes html5ever add `<tbody><tr>` and a `<tr>` adds `<tbody>`, so
/// `"<table><td>"` builds four levels where the markup opens two (R3). The implied names go on the
/// stack, so their own end tags close them and a `<td>` after `</td>` finds the row already open. A cell
/// inside a template's contents finds no table, so no section or row is implied there: the next cell
/// closes the open one and the parser keeps the cells siblings. Outside a table and a template a cell
/// is left at one level, the same over-count every stray tag gets. A start tag matching a table or
/// template cell closes the cell or row the parser's own end-tag rules would, even with no table open.
fn push_start<'a>(open: &mut Open<'a>, name: &'a [u8]) {
    // U3: the end tags the parser implies for siblings. These start tags close the innermost element of
    // the same family (a `p` in button scope, an open `li`, `option`, `dt`/`dd`), and the element is the
    // innermost one, so this is a pop and never a walk. Without it `<p>x` repeated 9 000 times scans as
    // 9 000 levels deep and an ordinary long page is refused.
    let mut closed_p = false;
    if named(&["li", "dt", "dd"], name) && open.top_is(&["p"]) {
        open.pop();
        closed_p = true;
    }
    let family: &[&str] = if named(&["p"], name) {
        &["p"]
    } else if named(&["li"], name) {
        &["li"]
    } else if named(&["dt", "dd"], name) {
        &["dt", "dd"]
    } else if open.foreign == 0 && named(&["option", "optgroup"], name) {
        // V1: in svg/math these are foreign elements and nest.
        &["option"]
    } else {
        &[]
    };
    if open.top_is(family) {
        open.pop();
        closed_p |= named(&["p"], name);
    }
    // A `<p>` or a block start tag closes an open `<p>` in button scope even when elements sit
    // above it: `<span><p>a<p>b</span>` repeats without nesting in the parser, so the next `<p>`
    // pops the old one through the span using its stack position. Formatting elements above the
    // `<p>` are left to the safe over-count here, as the scan does not model the parser's
    // active-formatting reconstruction; inside foreign content the parser's in-body rule does not
    // run either, so `foreign` must be zero.
    if open.foreign == 0
        && !closed_p
        && named(&CLOSES_P, name)
        && open.in_button_scope(b"p")
        && let Some(at) = open.last_index(b"p")
        && !open.any_above(&FORMATTING, at)
    {
        open.pop_through(at);
    }
    // V1/V1b: the parser closes an open optgroup only while a select is in default scope; elsewhere they
    // nest, and a `<marquee>`, `<object>` or `<applet>` between the select and the optgroup is a boundary.
    if open.foreign == 0
        && named(&["optgroup"], name)
        && open.top_is(&["optgroup"])
        && open.in_default_scope(b"select")
    {
        open.pop();
    }
    // A cell's family can be open without a table: inside a template's contents the in-template
    // insertion mode inserts the cell and the next cell closes it, so the parser keeps the cells
    // siblings. The pop rules run with either open; the section and row implied around a cell are a
    // table's own, so a template's cell gets no implied levels. Inside svg/math a cell or a
    // "template" is a foreign element and nests (the parser's in-template mode never runs there), so
    // the rules apply only outside foreign content.
    let in_table = open.foreign == 0 && !open.tables.is_empty();
    let in_template = open.foreign == 0 && open.last_index(b"template").is_some();
    if !in_table && !in_template {
        open.push(name);
        return;
    }
    if named(&CELLS, name) {
        // A cell start tag closes the cell that is open, then opens in the row it was in; a row start tag
        // closes the open cell and row first. Those are the innermost elements, so this is a pop each and
        // never a walk down the stack.
        if open.top_is(&CELLS) {
            open.pop();
        }
        if in_table && !open.top_is(&["tr"]) {
            if !open.top_is(&ROWS) {
                open.push(b"tbody");
            }
            open.push(b"tr");
        }
        open.push(name);
    } else if named(&["tr"], name) {
        if open.top_is(&CELLS) {
            open.pop();
        }
        if open.top_is(&["tr"]) {
            open.pop();
        }
        if in_table && !open.top_is(&ROWS) {
            open.push(b"tbody");
        }
        open.push(name);
    } else {
        open.push(name);
    }
}

/// What the cheap markup scan says about a page, before it is parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scan {
    /// The deepest the open-element stack gets, capped at [`TOO_DEEP`].
    pub depth: usize,
    /// An upper bound on the elements the parse can create, capped at `MAX_NODES + 1`: one per start tag,
    /// plus the elements an active-formatting reconstruction can add (T2).
    pub nodes: usize,
    /// The most attributes any one tag carries; the scan stops at the first tag past [`MAX_ATTRIBUTES`].
    pub attributes: usize,
}

impl Scan {
    /// The page to show instead of parsing this markup, `None` when it is within every limit.
    pub fn refusal(&self) -> Option<String> {
        if self.depth > MAX_DEPTH {
            Some(refusal(self.depth))
        } else if self.nodes > MAX_NODES {
            Some(refusal_nodes(self.nodes))
        } else {
            (self.attributes > MAX_ATTRIBUTES).then(refusal_attributes)
        }
    }
}

/// The deepest nesting `html` can produce, as an upper bound (see the module doc). Stops at
/// [`TOO_DEEP`] rather than counting the rest of a page that is already past the limit.
pub fn nesting_depth(html: &str) -> usize {
    scan(html).depth
}

/// What the markup itself says, in one pass: the depth the open-element stack reaches and an upper bound
/// on the elements the parser will build. Cheap by design — it is an early exit, not the guard: the page
/// is measured again from the DOM it actually produced (T2).
pub fn scan(html: &str) -> Scan {
    let bytes = html.as_bytes();
    let mut at = 0;
    let mut open = Open::new();
    let mut deepest = 0usize;
    // T2: `<b>` stays in the parser's list of active formatting elements after `</div>` pops it off the
    // stack, and the next formatting start tag reopens every listed element. `active` over-counts that
    // list — it only ever grows on a formatting start tag and shrinks on a matching end tag or a marker —
    // so `nodes` is an upper bound and a page cannot slip under it.
    let mut active = 0usize;
    // U2: how many of those entries each formatting name holds, so an end tag for a name the list does not
    // hold (a stray `</i>`) cannot lower `active` while the parser's list stays full.
    let mut listed = [0usize; FORMATTING.len()];
    let mut nodes = 1usize;
    let mut attributes = 0usize;
    // The attributes every `<html>` and `<body>` so far has written: what the next one is merged into.
    let mut merged = 0usize;
    while at < bytes.len() {
        let Some(offset) = bytes[at..].iter().position(|byte| *byte == b'<') else {
            break;
        };
        at += offset;
        let next = bytes.get(at + 1).copied();
        // A comment (whose own `>`s are inside it) opens nothing, and neither does a doctype or a
        // processing instruction.
        if bytes[at..].starts_with(b"<!--") {
            at = skip_comment(bytes, at);
            continue;
        }
        if next == Some(b'!') || next == Some(b'?') {
            at = past_gt(bytes, at);
            continue;
        }
        if next == Some(b'/') {
            // An end tag closes the nearest open element of that name; one with no name (`</>`, which the
            // tokenizer drops) or none open is ignored. A formatting element closed from underneath is
            // reinvented inside the element above it, so its level is not lost: `<b><div></b>` × 20 000
            // nests 20 000 levels deep while the markup's own stack never exceeds 2 (S10, B3).
            let mut end = past_gt(bytes, at);
            if let Some(name) = tag_name(bytes, at + 2) {
                let written;
                (end, written) = tag(bytes, at + 2);
                attributes = attributes.max(written);
                if attributes > MAX_ATTRIBUTES {
                    break;
                }
                if let Some(i) = FORMATTING
                    .iter()
                    .position(|f| name.eq_ignore_ascii_case(f.as_bytes()))
                    && listed[i] > 0
                {
                    listed[i] -= 1;
                    active = active.saturating_sub(1);
                }
                // U2: an end tag the parser answers with an element: `</br>` is a `<br>`, and `</p>` with no `p`
                // open inserts one, so 32 MiB of `</p>` is millions of elements the scan would not count.
                if named(&["br"], name) || (named(&["p"], name) && open.last_index(name).is_none())
                {
                    nodes = nodes.saturating_add(1);
                    if nodes > MAX_NODES {
                        return Scan {
                            depth: deepest,
                            nodes: MAX_NODES + 1,
                            attributes,
                        };
                    }
                }
                // `</body>` and `</html>` never pop the parser's stack: it switches to after body
                // and reprocesses the next tag in body, so counting them as closes would hide the
                // nesting that follows. The generic special-element stop can hide the close behind a
                // special, but not behind an ordinary or formatting element.
                if !named(&["body", "html"], name) && open.close(name) == Some(true) {
                    // `close` popped the element and everything above it; when it reports that the
                    // element must be reinvented, put it back inside the element above it. That push
                    // cannot raise the maximum, which the close has already set (S10, B3).
                    open.push(name);
                }
            }
            at = end;
            continue;
        }
        let Some(name) = tag_name(bytes, at + 1) else {
            // A `<` that is not a tag (`a < b`): text, skip it.
            at += 1;
            continue;
        };
        let (end, written) = tag(bytes, at + 1);
        at = end;
        attributes = attributes.max(written);
        if attributes > MAX_ATTRIBUTES {
            break;
        }
        if named(&["html", "body"], name) {
            nodes = nodes.saturating_add(merged);
            merged = merged.saturating_add(written);
        }
        if named(&VOID, name) {
            // A void element is still a node the parser creates: `<br>` must count toward the upper
            // bound, or a page of them slips past the scan (the measured tree still catches it, but
            // the pre-parse iframe reservation relied on this bound).
            nodes = nodes.saturating_add(1);
            // A `<col>` in a table makes the parser insert a `<colgroup>` around it: the col itself is void
            // and opens nothing, but the section it lands in is a level (R3).
            if named(&["col"], name) && !open.tables.is_empty() && !open.top_is(&["colgroup"]) {
                nodes = nodes.saturating_add(1);
                open.push(b"colgroup");
            }
        } else {
            // `/>` does not close an HTML element — only foreign content honours it — so `<div/>` opens a
            // div, and counting it as open everywhere over-estimates at worst.
            let fmt = FORMATTING
                .iter()
                .position(|f| name.eq_ignore_ascii_case(f.as_bytes()));
            nodes = nodes.saturating_add(1 + if fmt.is_some() { active } else { 0 });
            if let Some(i) = fmt {
                active = active.saturating_add(1);
                listed[i] += 1;
            } else if named(&MARKERS, name) {
                active = 0;
                listed = [0; FORMATTING.len()];
            }
            push_start(&mut open, name);
        }
        deepest = deepest.max(open.depth());
        if deepest > MAX_DEPTH {
            return Scan {
                depth: TOO_DEEP,
                nodes,
                attributes,
            };
        }
        if nodes > MAX_NODES {
            return Scan {
                depth: deepest,
                nodes: MAX_NODES + 1,
                attributes,
            };
        }
        if !named(&VOID, name) && open.foreign == 0 && named(&RAW_TEXT, name) {
            at = skip_raw_text(bytes, at, name);
        }
    }
    Scan {
        depth: deepest,
        nodes,
        attributes,
    }
}

/// What the DOM a page parsed into actually measures (T2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Built {
    /// The deepest node, the document itself at 1, capped at `MAX_DEPTH + IMPLIED + 1`.
    pub depth: usize,
    /// Every node, capped at `MAX_NODES + 1`.
    pub nodes: usize,
    /// The text the tree carries, in bytes, capped at `MAX_TEXT_BYTES + 1`.
    pub text: usize,
}

/// Most text a page may carry, in bytes (J3). The style and line-breaking pass that follows is Rust, on the
/// window thread, where neither the JS budget nor the interrupt handler reaches, and its cost follows the
/// text: measured in a debug build on this laptop (build a page, give it an 800x600 viewport, time
/// `resolve_at_time_origin`), 64 KiB in one unbroken run laid out in 0.5 s, 256 KiB in 1.5 s, 1 MiB in 5.1 s,
/// 1 MiB of ordinary spaced text in 6.6 s, 1 MiB split over sixteen runs in 5.1 s, and 16 MiB in 81 s — so
/// it is about 5 s per MiB whatever the shape. A page at this cap therefore lays out in about 10 s, inside
/// the J3 corpus limit of 60 s with room for a machine several times slower.
pub const MAX_TEXT_BYTES: usize = 2 << 20;

/// The levels the parser puts above the markup: the document node, `html` and `body`.
pub const IMPLIED: usize = 3;

/// Walk `doc` and measure it — the guard the scan can only predict (T2). Iterative, so a deep tree cannot
/// overflow the stack it is meant to protect, and it stops as soon as any limit is passed.
pub fn measure(doc: &BaseDocument) -> Built {
    let root = doc.root_node().id;
    let mut stack = vec![(root, 1usize)];
    let mut built = Built {
        depth: 0,
        nodes: 0,
        text: 0,
    };
    while let Some((id, depth)) = stack.pop() {
        built.nodes += 1;
        built.depth = built.depth.max(depth);
        if built.depth > MAX_DEPTH + IMPLIED {
            built.depth = MAX_DEPTH + IMPLIED + 1;
            return built;
        }
        if built.nodes > MAX_NODES {
            built.nodes = MAX_NODES + 1;
            return built;
        }
        if let Some(node) = doc.get_node(id) {
            // J3: what the text costs is what layout costs, and layout runs after the scripts.
            if let Some(text) = node.text_data()
                && !is_non_rendered_text(doc, id)
            {
                built.text += text.content.len();
                if built.text > MAX_TEXT_BYTES {
                    built.text = MAX_TEXT_BYTES + 1;
                    return built;
                }
            }
            stack.extend(node.children.iter().map(|child| (*child, depth + 1)));
        }
    }
    built
}

/// The index just past the token that ends the comment starting at `at` (the end of the input when it
/// never closes, which is what the tokenizer does with it too). `-->` is the ordinary ending; `<!-->`
/// and `<!--->` close an empty comment at once (abrupt-closing-of-empty-comment and the comment start
/// dash state), and `--!>` closes one from the comment end bang state.
fn skip_comment(bytes: &[u8], at: usize) -> usize {
    // Handling only `-->` let `<!-->` hide the whole rest of a page from the scan, and with it the
    // node bound that refuses an active-formatting reconstruction before the parser (T2).
    if bytes.get(at + 4) == Some(&b'>') {
        return at + 5;
    }
    if bytes.get(at + 4) == Some(&b'-') && bytes.get(at + 5) == Some(&b'>') {
        return at + 6;
    }
    let mut probe = at + 4;
    while probe + 3 <= bytes.len() {
        if &bytes[probe..probe + 3] == b"-->" {
            return probe + 3;
        }
        if probe + 4 <= bytes.len() && &bytes[probe..probe + 4] == b"--!>" {
            return probe + 4;
        }
        probe += 1;
    }
    bytes.len()
}

/// The index just past the next `>` at or after `at` (the end of `html` when there is none).
fn past_gt(bytes: &[u8], at: usize) -> usize {
    match bytes[at..].iter().position(|byte| *byte == b'>') {
        Some(offset) => at + offset + 1,
        None => bytes.len(),
    }
}

/// Where the tag whose name starts at `at` ends and how many attributes it writes, repeated names included,
/// as the tokenizer reads it: a `>` inside a quoted value is part of the value.
fn tag(bytes: &[u8], at: usize) -> (usize, usize) {
    let until = |at: usize, stop: &dyn Fn(u8) -> bool| {
        let rest = bytes.get(at..).unwrap_or_default();
        at + rest.iter().position(|b| stop(*b)).unwrap_or(rest.len())
    };
    let space = |b: u8| matches!(b, b'\t' | b'\n' | b'\x0c' | b'\r' | b' ');
    let mut at = until(at, &|b| space(b) || matches!(b, b'/' | b'>'));
    let mut written = 0;
    loop {
        at = until(at, &|b| !space(b) && b != b'/');
        match bytes.get(at) {
            None => return (bytes.len(), written),
            Some(b'>') => return (at + 1, written),
            Some(_) => written += 1,
        }
        // The first byte is part of the name whatever it is, `=` included.
        at = until(at + 1, &|b| space(b) || matches!(b, b'/' | b'>' | b'='));
        at = until(at, &|b| !space(b));
        if bytes.get(at) != Some(&b'=') {
            continue;
        }
        at = until(at + 1, &|b| !space(b));
        at = match bytes.get(at) {
            Some(&quote @ (b'"' | b'\'')) => until(at + 1, &|b| b == quote) + 1,
            _ => until(at, &|b| space(b) || b == b'>'),
        };
    }
}

/// The bytes of the element name opening at `at`, if the bytes there start one: a letter, then name
/// characters. Borrowed from the document, never copied.
fn tag_name(bytes: &[u8], at: usize) -> Option<&[u8]> {
    let first = *bytes.get(at)?;
    if !first.is_ascii_alphabetic() {
        return None;
    }
    let mut end = at + 1;
    while let Some(byte) = bytes.get(end)
        && (byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':'))
    {
        end += 1;
    }
    Some(&bytes[at..end])
}

/// The index of the `</name` that ends a raw-text element whose content starts at `at`, so its content is
/// skipped; the end of the input when there is none (`<plaintext>` never closes). Searched in place and
/// ASCII-case-insensitively, one byte at a time, so the whole scan stays linear (N2).
fn skip_raw_text(bytes: &[u8], at: usize, name: &[u8]) -> usize {
    let mut probe = at;
    while probe + 2 + name.len() <= bytes.len() {
        if bytes[probe] == b'<'
            && bytes[probe + 1] == b'/'
            && bytes[probe + 2..probe + 2 + name.len()].eq_ignore_ascii_case(name)
        {
            return probe;
        }
        probe += 1;
    }
    bytes.len()
}

/// The page shown instead of markup that nests deeper than [`MAX_DEPTH`]. Built here, not parsed: it is
/// the one document that must never be refused by its own guard. Nothing from the page goes into it — the
/// two numbers are ours and the URL is already in the title bar — so there is nothing to escape.
///
/// A depth of [`TOO_DEEP`] is the scan's saturated answer, so the page says "more than the limit" rather
/// than naming a number it did not count.
pub fn refusal(nesting: usize) -> String {
    let deep = if nesting > MAX_DEPTH {
        format!("more than {MAX_DEPTH}")
    } else {
        nesting.to_string()
    };
    format!(
        "<!doctype html><html><head><title>Page nests too deeply (limit {MAX_DEPTH})</title></head>\
         <body style=\"font-family:sans-serif;margin:48px;max-width:640px\">\
         <h1>Page nests too deeply</h1>\
         <p id=\"reason\">This page nests elements {deep} levels deep. The limit is {MAX_DEPTH}: building, styling \
         and laying out a tree costs stack per level, and a deeper page would crash the browser.</p>\
         <p>Alt+Left goes back.</p></body></html>"
    )
}

/// The refusal page for a tree [`measure`] found over any limit, `None` when it is within all of them. One
/// place for the rule the parse and every later script change are judged by (F1).
pub fn over_limit(built: &Built) -> Option<String> {
    if built.depth > MAX_DEPTH + IMPLIED {
        Some(refusal(built.depth))
    } else if built.nodes > MAX_NODES {
        Some(refusal_nodes(built.nodes))
    } else if built.text > MAX_TEXT_BYTES {
        Some(refusal_text(built.text))
    } else {
        None
    }
}

/// The page shown instead of one carrying more than [`MAX_TEXT_BYTES`] of text (J3). Same shape and the same
/// title, because the reason the user cares about is the same — the page was refused, not loaded.
pub fn refusal_text(bytes: usize) -> String {
    let size = if bytes > MAX_TEXT_BYTES {
        format!("more than {} MiB", MAX_TEXT_BYTES >> 20)
    } else {
        format!("{} KiB", bytes >> 10)
    };
    format!(
        "<!doctype html><html><head><title>Page has too much text (limit {} MiB)</title></head>\
         <body style=\"font-family:sans-serif;margin:48px;max-width:640px\">\
         <h1>Page has too much text</h1>\
         <p id=\"reason\">This page carries {size} of text. The limit is {} MiB: laying out more would \
         freeze the window for minutes, and the layout pass cannot be interrupted.</p>\
         <p>Alt+Left goes back.</p></body></html>",
        MAX_TEXT_BYTES >> 20,
        MAX_TEXT_BYTES >> 20
    )
}

/// The page shown instead of one with a tag past [`MAX_ATTRIBUTES`]. Same shape as [`refusal`].
pub fn refusal_attributes() -> String {
    format!(
        "<!doctype html><html><head><title>Page has a tag with too many attributes (limit {MAX_ATTRIBUTES})</title></head>\
         <body style=\"font-family:sans-serif;margin:48px;max-width:640px\">\
         <h1>Page has a tag with too many attributes</h1>\
         <p id=\"reason\">One tag of this page carries more than {MAX_ATTRIBUTES} attributes. Reading a tag that \
         long would freeze the window, so the page is refused.</p>\
         <p>Alt+Left goes back.</p></body></html>"
    )
}

/// The page shown instead of one that builds more than [`MAX_NODES`] elements (T2). Same shape as
/// [`refusal`], titled for the limit it met: the page was refused for its size, not its nesting.
pub fn refusal_nodes(nodes: usize) -> String {
    let many = if nodes > MAX_NODES {
        format!("more than {MAX_NODES}")
    } else {
        nodes.to_string()
    };
    format!(
        "<!doctype html><html><head><title>Page has too many nodes (limit {MAX_NODES})</title></head>\
         <body style=\"font-family:sans-serif;margin:48px;max-width:640px\">\
         <h1>Page has too many nodes</h1>\
         <p id=\"nodes\">This page builds {many} elements. The limit is {MAX_NODES}: styling and laying out \
         a tree that size would exhaust the browser's memory, so it is refused.</p>\
         <p>Alt+Left goes back.</p></body></html>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn void_start_tags_are_counted_as_nodes() {
        // The scan is an upper bound on what the parser builds; a page of `<br>` used to scan as one
        // node while the tree built one per tag.
        assert_eq!(scan("<br><br><img src=x>").nodes, 4);
    }

    #[test]
    fn a_tag_ends_and_counts_its_attributes_where_the_parser_does() {
        // Every way to write an attribute, each name once: the parser itself says how many there are.
        let every = "<a =p b c=d e = f g='h > i' j=\"k\"l/m =n/o q=>";
        let doc = blitz_html::HtmlDocument::from_html(every, Default::default());
        let id = doc.query_selector("a").ok().flatten().expect("the element");
        let parsed = doc
            .get_node(id)
            .and_then(|node| node.attrs())
            .expect("an element");
        assert_eq!(parsed.len(), 9);
        for (html, attributes, depth) in [
            ("<a>", 0, 1),
            (every, 9, 1),
            // A quoted `>` does not end the tag, so what follows it is not markup, and what follows the tag is.
            ("<a b='><plaintext>'><i><i>", 1, 3),
            ("<a b=\"<i><i><i>\">", 1, 1),
            ("<a b='", 1, 1),
            ("<a></a b c>", 2, 1),
            ("<title><a b c></title>", 0, 1),
            ("<!-- <a b c> -->", 0, 0),
        ] {
            let scan = scan(html);
            assert_eq!((scan.attributes, scan.depth), (attributes, depth), "{html}");
        }
    }

    #[test]
    fn a_tag_with_too_many_attributes_is_refused() {
        let page = |n: usize| format!("<div{}>", " a".repeat(n));
        assert_eq!(scan(&page(MAX_ATTRIBUTES)).refusal(), None);
        let refused = scan(&page(MAX_ATTRIBUTES + 1)).refusal().expect("refused");
        assert!(
            refused.contains("too many attributes (limit 1024)"),
            "{refused}"
        );
        assert_eq!(scan(&refused).refusal(), None);
        // Each of these is short, but the first `<html>` gathers them all and every one re-reads them.
        assert!(scan(&"<html a>".repeat(2000)).refusal().is_some());
        assert_eq!(scan("<html a b><body c d>x").nodes, 5);
    }

    #[test]
    fn end_tags_that_make_elements_are_charged_and_stray_ones_keep_the_list() {
        // U2: `</br>` is a `<br>` and a `</p>` with no `p` open inserts one.
        assert!(scan(&"</p>".repeat(MAX_NODES + 5)).nodes > MAX_NODES);
        assert!(scan(&"</br>".repeat(MAX_NODES + 5)).nodes > MAX_NODES);
        // A `</p>` that closes an open `p` makes nothing new.
        assert_eq!(scan(&"<p>x</p>".repeat(1000)).nodes, 1001);
        // A stray `</i>` leaves the parser's list of 1000 `<b>` alone, so the next `<b>` still pays for them.
        let html = format!("{}{}<b>", "<b>".repeat(1000), "</i>".repeat(1000));
        assert_eq!(scan(&html).nodes, 501_502);
        // A matching end tag does remove the entry.
        let html = format!("{}{}<b>", "<b>".repeat(1000), "</b>".repeat(1000));
        assert_eq!(scan(&html).nodes, 500_502);
    }

    #[test]
    fn unclosed_siblings_the_parser_closes_are_one_level() {
        for (wrap, item) in [
            ("", "<p>x"),
            ("<ul>", "<li>x"),
            ("<ul>", "<li><p>x"),
            ("<select>", "<option>x"),
            ("<select>", "<optgroup><option>x"),
            ("<dl>", "<dt>x<dd>y"),
        ] {
            let html = format!("{wrap}{}", item.repeat(10_000));
            let depth = nesting_depth(&html);
            assert!(depth <= 4, "{item:?} x 10 000 scanned as depth {depth}");
        }
        // A `<p>` inside a different element still nests.
        assert_eq!(nesting_depth("<p><b><p>"), 3);
    }

    #[test]
    fn the_scan_counts_nesting() {
        assert_eq!(nesting_depth(""), 0);
        assert_eq!(nesting_depth("plain text only"), 0);
        assert_eq!(nesting_depth("<div></div>"), 1);
        assert_eq!(nesting_depth("<div><p><b>x</b></p></div>"), 3);
        // Siblings are one level; a closed tree's maximum is not its count of tags.
        assert_eq!(nesting_depth("<div><p>x</p><p>y</p></div>"), 2);
        // Void elements open nothing; `/>` does not close an HTML element, so a non-void one does open.
        assert_eq!(nesting_depth("<div><br><img src=x><hr></div>"), 1);
        assert_eq!(nesting_depth("<div><custom/></div>"), 2);
        assert_eq!(nesting_depth(&"<div/>".repeat(3)), 3);
        // A `<` that is not a tag is text, and a comment or a doctype opens nothing.
        assert_eq!(nesting_depth("<p>a < b</p>"), 1);
        assert_eq!(
            nesting_depth("<!doctype html><!-- <div><div> --><p>x</p>"),
            1
        );
        // A comment's own `>`s are inside it, so they cannot end the skip.
        assert_eq!(nesting_depth("<!-- <div> --><div>x</div>"), 1);
        assert_eq!(nesting_depth("<div><!-- not closed"), 1);
        // Tags inside raw text are text.
        assert_eq!(
            nesting_depth("<script>if (a<b) { x = '<div>'; }</script>"),
            1
        );
        assert_eq!(
            nesting_depth("<div><style>a > b { }</style><title><i></title></div>"),
            2
        );
        // Style and title are siblings in the same div, not nested in each other.
        assert_eq!(
            nesting_depth("<style>a > b { }</style><title><div></title>"),
            1,
            "a closed raw-text element does not nest the next one"
        );
        assert_eq!(nesting_depth("<plaintext><div><div>"), 1);
    }

    /// A comment also closes abruptly — `<!-->` and `<!--->` (the tokenizer's empty-comment states)
    /// and `--!>` (comment end bang) — so a page that opens one and never writes `-->` must not hide
    /// the rest of the document from the scan. The node bound is what refuses an active-formatting
    /// reconstruction before the parser spends the memory (T2), so the hidden tail here is the 4,000
    /// distinct `<b>` that reopen each other.
    #[test]
    fn a_comment_that_closes_abruptly_does_not_hide_the_page() {
        assert_eq!(nesting_depth("<!--><div><div><div>"), 3);
        assert_eq!(nesting_depth("<!---><div><div><div>"), 3);
        assert_eq!(nesting_depth("<!-- a --!><div><div><div>"), 3);
        let mut hostile = String::from("<!-->");
        hostile.extend((0..4000).map(|i| format!("<b id={i}>")));
        hostile.push_str(&"<div>x</div>".repeat(4000));
        let scanned = scan(&hostile);
        assert!(
            scanned.nodes > MAX_NODES,
            "the scan counted {} nodes for the hidden tail",
            scanned.nodes
        );
    }

    #[test]
    fn an_end_tag_closes_only_the_element_it_names() {
        // The parser ignores an end tag with nothing to close, so the scan may not take a level for it.
        assert_eq!(nesting_depth(&"<div></i>".repeat(100)), 100);
        assert_eq!(nesting_depth(&"<div></>".repeat(100)), 100);
        assert_eq!(nesting_depth("</div></div></>"), 0);
        // A closing tag closes what is still open inside it, and nothing else.
        assert_eq!(nesting_depth("<div><span></div><span>"), 2);
        assert_eq!(nesting_depth("<div><span>x</span></div>"), 2);
        // Names are matched ASCII-case-insensitively, as the tokenizer matches them.
        assert_eq!(nesting_depth("<DIV><SPAN></div>"), 2);
        assert_eq!(nesting_depth("<DiV></DIV>"), 1);
        // A formatting element closed from underneath is reinvented there, so its level comes back; the
        // same end tag for a non-formatting element closes everything up to it, as the parser does.
        assert_eq!(nesting_depth(&"<b><div></b>".repeat(10)), 11);
        assert_eq!(nesting_depth(&"<div><span></div>".repeat(100)), 2);
    }

    #[test]
    fn a_table_counts_the_levels_the_parser_inserts() {
        // A `<td>` in table mode builds `<tbody><tr><td>`: four levels for two tags (R3).
        assert_eq!(nesting_depth("<table><td>x</td></table>"), 4);
        assert_eq!(nesting_depth("<table><tr><td>x</td></tr></table>"), 4);
        assert_eq!(
            nesting_depth("<table><tbody><tr><td>x</td></tr></tbody></table>"),
            4
        );
        // A second cell finds the row already open, and a second row the section.
        assert_eq!(nesting_depth("<table><tr><td>a<td>b</table>"), 4);
        assert_eq!(nesting_depth("<table><tr><td>a<tr><td>b</table>"), 4);
        // The implied elements have end tags of their own, which the markup may use.
        assert_eq!(nesting_depth("<table><td>a</td><td>b</td></table>"), 4);
        // Nesting a table inside a cell nests the whole four levels again.
        assert_eq!(nesting_depth(&"<table><td>".repeat(2)), 8);
        // Outside a table a cell is a tag like any other: one level, the safe direction.
        assert_eq!(nesting_depth("<div><td><div>"), 3);
        assert_eq!(nesting_depth("<table><tr><td>a</td></tr></table><td>"), 4);
    }

    /// A cell inside a template's contents is not a stray tag: the in-template insertion mode
    /// inserts it, and the next cell closes it, so unclosed cells stay one level. The same rules
    /// run in a table; outside both a stray cell keeps its over-count.
    #[test]
    fn unclosed_cells_in_a_template_stay_siblings() {
        assert_eq!(
            nesting_depth(&format!("<template><tr>{}", "<td>x".repeat(10_000))),
            3,
            "cells the parser keeps as siblings stacked up"
        );
    }

    /// A `template` inside svg is a foreign element, not an HTML template: its cells are foreign
    /// elements and nest, so the template rule must not close them.
    #[test]
    fn a_foreign_template_does_not_close_its_cells() {
        assert_eq!(
            nesting_depth(&format!("<svg><template>{}", "<td>".repeat(3_000))),
            3_002,
            "foreign cells were closed as a template's siblings"
        );
    }

    /// `</body>` and `</html>` never pop the parser's stack — it only switches the insertion mode
    /// and goes on in body — so a span after one nests inside the previous one. A special element
    /// above the body already stopped the scan's generic end tag; a formatting or ordinary one did
    /// not, and the scan then closed the nest the parser keeps.
    #[test]
    fn an_ignored_body_or_html_end_tag_does_not_close_the_nest() {
        assert_eq!(
            nesting_depth(&format!("<body>{}", "<span></body>".repeat(3))),
            4
        );
        assert_eq!(
            nesting_depth(&format!("<html>{}", "<span></html>".repeat(3))),
            4
        );
    }

    #[test]
    fn the_scan_stops_at_the_cap() {
        // Past the limit the answer is the saturated one, not the page's real depth: counting the rest of
        // a 32 MiB page is what the early return exists to avoid (R2).
        assert_eq!(nesting_depth(&"<div>".repeat(MAX_DEPTH)), MAX_DEPTH);
        assert_eq!(nesting_depth(&"<div>".repeat(MAX_DEPTH + 1)), TOO_DEEP);
        assert_eq!(nesting_depth(&"<div>".repeat(50_000)), TOO_DEEP);
        assert_eq!(nesting_depth(&"<table><td>".repeat(50_000)), TOO_DEEP);
    }

    #[test]
    fn every_raw_text_element_hides_the_tags_inside_it() {
        for name in [
            "script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes",
        ] {
            // The `</div>` inside is text, not the end of the div the raw text sits in.
            let html = format!("<div><{name}></div></{name}>");
            assert_eq!(nesting_depth(&html), 2, "{html}");
        }
        // The search for the end tag is ASCII-case-insensitive, on the bytes themselves.
        assert_eq!(nesting_depth("<div><XMP></div></XMP>"), 2);
        // `<plaintext>` has no end tag: it takes the rest of the document as text.
        assert_eq!(nesting_depth("<div><plaintext></div><div>"), 2);
    }

    #[test]
    fn the_boundary_is_exactly_the_limit() {
        assert_eq!(nesting_depth(&"<div>".repeat(MAX_DEPTH)), MAX_DEPTH);
        assert_eq!(nesting_depth(&"<div>".repeat(MAX_DEPTH + 1)), MAX_DEPTH + 1);
        // Unclosed tags count, which is the over-estimate the module doc describes.
        assert_eq!(nesting_depth("<b><b><b>"), 3);
        // U3: unclosed siblings are siblings, not nesting.
        assert_eq!(nesting_depth("<p><p><p>"), 1);
    }

    #[test]
    fn the_refusal_names_the_limit_and_is_a_flat_page() {
        // `build_page` passes what the scan answered, which past the limit is [`TOO_DEEP`]: the page says
        // "more than the limit" because the exact depth is what the early return stopped counting.
        let page = refusal(TOO_DEEP);
        assert!(page.contains("nests too deeply"), "{page}");
        assert!(page.contains(&MAX_DEPTH.to_string()), "{page}");
        assert!(page.contains("more than 8192"), "{page}");
        assert!(nesting_depth(&page) <= 4, "the refusal itself is shallow");
    }

    /// The node-count refusal names the node limit, not the nesting one: the page it replaces was
    /// refused for its size, and the title must say which limit it met.
    #[test]
    fn the_node_refusal_names_the_node_limit() {
        let page = refusal_nodes(MAX_NODES + 1);
        assert!(
            page.contains(&format!("too many nodes (limit {MAX_NODES})")),
            "{page}"
        );
        assert!(!page.contains("nests too deeply"), "{page}");
        assert!(page.contains(&format!("more than {MAX_NODES}")), "{page}");
    }
}
