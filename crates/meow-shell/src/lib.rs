//! The document the window shows. Kept out of `main.rs` so a test can build it without a window.

use std::cell::{Cell, OnceCell};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};
use std::time::Duration;

pub mod chrome;
pub mod crash;
pub mod depth;
pub mod exit;
pub mod file_picker;
pub mod find;
pub mod gpu;
pub mod help;
pub mod input_probe;
pub mod interact;
pub mod loading;
pub mod nav;
pub mod page;
pub mod scheme;
pub mod screenshot;
pub mod session;
pub mod settings;
pub mod smooth_scroll;
pub mod source;
pub mod store;

/// The temp-dir guard the tests use: one file in `tests/common`, compiled here too so the unit tests
/// drop their directories the way the integration tests do.
#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod test_tmp;

use blitz_dom::{DocumentConfig, FontContext, LocalName, QualName, UserAgentStylesheet, ns};
use blitz_html::HtmlDocument;
use blitz_shell::{BlitzShellEvent, BlitzShellProxy};
use blitz_traits::shell::ShellProvider;
use meow_net::MeowNetProvider;
use parley::fontique::Blob;

/// The cell a tab's `window.name` lives in (`window-name` task). The shell creates one per tab and
/// hands the same cell to every document it builds in that tab, so a name a page writes survives a
/// navigation or a reload, a new tab starts with the empty string, and two tabs never share one. The
/// cell also remembers the site that wrote the name, so the next origin starts without it.
pub type WindowName = std::rc::Rc<meow_js::WindowName>;

/// A new tab's name: the empty string until a page writes it.
pub fn new_window_name() -> WindowName {
    std::rc::Rc::new(meow_js::WindowName::default())
}

/// R32: the URL relative references in the page resolve against. http(s) and `file` targets are a
/// document this browser loads, so they are their own base; a target with any other scheme (the
/// internal `meow://…` pages) is not a document to fetch and has none; anything else is a local path,
/// made absolute.
pub fn base_url(target: &str) -> Option<String> {
    if let Ok(url) = url::Url::parse(target) {
        return matches!(url.scheme(), "http" | "https" | "file").then(|| target.to_owned());
    }
    let path = std::path::absolute(target).ok()?;
    url::Url::from_file_path(&path).ok().map(String::from)
}

/// Build the page's document with sub-resources fetched through `MeowNetProvider`, scripts already run.
/// `shell` receives the redraw requests of resources that arrive after the first paint. The engine is
/// dropped: timers and listeners need [`build_page`].
pub fn build_document(
    html: &str,
    target: &str,
    shell: Option<Arc<dyn ShellProvider>>,
) -> HtmlDocument {
    build_page(html, target, shell).into_html()
}

/// efc3ebc review 1: the depth guard skips text under script/style/template/noscript because layout
/// never lays it out, but blitz's UA `display: none` for them is not `!important`, so an author rule
/// (`script{display:block}`) can force a big inert body to lay out while the guard skipped it. A UA
/// `!important` rule wins the cascade, so the exemption holds whatever the page asks.
fn inert_text_ua_sheet() -> UserAgentStylesheet {
    static SHEET: LazyLock<UserAgentStylesheet> = LazyLock::new(|| {
        UserAgentStylesheet::parse(
            "script, style, template, noscript { display: none !important; }",
        )
    });
    SHEET.clone()
}

/// Blitz parses with scripting off, so a `<noscript>`'s content is built as real elements — hidden by
/// [`inert_text_ua_sheet`], but there to query and to fetch — where a browser with scripting on keeps it as
/// raw text. It also starts an `<img src>` fetch while it parses the element, so an after-parse pass can
/// only drop the nodes, not the request. The content is therefore made text before the parse: the inner
/// markup of every `<noscript>` is HTML-escaped here, and the parser then builds the one text node a
/// scripting browser has, with the element and its attributes kept (D218). Comments and the raw-text
/// elements are skipped, so a `<noscript>` in a script string or a comment is left as it was.
fn noscript_text_markup(html: &str) -> std::borrow::Cow<'_, str> {
    let lower = html.to_ascii_lowercase();
    if !lower.contains("<noscript") {
        return std::borrow::Cow::Borrowed(html);
    }
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    while let Some(at) = lower[i..].find('<').map(|at| at + i) {
        out.push_str(&html[i..at]);
        if lower[at..].starts_with("<!--") {
            let stop = lower[at..]
                .find("-->")
                .map_or(html.len(), |end| at + end + 3);
            out.push_str(&html[at..stop]);
            i = stop;
            continue;
        }
        let Some(end) = tag_end(&lower, at) else {
            i = at;
            break;
        };
        let inner = &lower[at + 1..end];
        let name = inner
            .trim_end_matches('/')
            .trim()
            .split(|c: char| c.is_ascii_whitespace())
            .next()
            .unwrap_or_default();
        if matches!(name, "script" | "style" | "textarea" | "title") {
            let close = format!("</{name}");
            let stop = lower[end..]
                .find(&close)
                .and_then(|close| tag_end(&lower, end + close))
                .map_or(html.len(), |at| at + 1);
            out.push_str(&html[at..stop]);
            i = stop;
            continue;
        }
        if name == "noscript" {
            out.push_str(&html[at..=end]);
            // The content travels as a comment: html5ever's in-head noscript mode drops text but keeps
            // comments, and `noscript_text` turns the comment's data into the text node on the other side.
            // The escaping leaves no literal `-->`, so the comment cannot end before its own marker.
            out.push_str("<!--");
            let close = lower[end..].find("</noscript").map(|at| at + end);
            let Some(close) = close else {
                escape_markup(&html[end + 1..], &mut out);
                out.push_str("-->");
                return std::borrow::Cow::Owned(out);
            };
            escape_markup(&html[end + 1..close], &mut out);
            out.push_str("-->");
            let stop = tag_end(&lower, close).map_or(html.len(), |at| at + 1);
            out.push_str(&html[close..stop]);
            i = stop;
            continue;
        }
        out.push_str(&html[at..=end]);
        i = end + 1;
    }
    out.push_str(&html[i..]);
    std::borrow::Cow::Owned(out)
}

/// The `>` that ends the tag starting at `at`, skipping one inside a quoted attribute value, or `None` when
/// the tag never ends (the rest of the markup is then text, as the parser sees it).
fn tag_end(lower: &str, at: usize) -> Option<usize> {
    let mut quote = None;
    for (offset, c) in lower[at..].char_indices() {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(at + offset),
            _ => {}
        }
    }
    None
}

/// `markup` as text: escaped, so the parser holds it as one text node and `innerHTML` shows it back as the
/// markup it came from.
fn escape_markup(markup: &str, out: &mut String) {
    for c in markup.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
}

/// [`escape_markup`]'s inverse, one pass so a `&amp;lt;` in the page comes back as `&amp;lt;` and not as
/// `<` — the comment carrier holds the escaped markup, the text node a scripting browser has holds the
/// markup itself.
fn unescape_markup(markup: &str) -> String {
    let mut out = String::with_capacity(markup.len());
    let mut rest = markup;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (text, len) = if rest.starts_with("&lt;") {
            ("<", 4)
        } else if rest.starts_with("&gt;") {
            (">", 4)
        } else if rest.starts_with("&amp;") {
            ("&", 5)
        } else {
            ("&", 1)
        };
        out.push_str(text);
        rest = &rest[len..];
    }
    out.push_str(rest);
    out
}

/// The comment carrier [`noscript_text_markup`] left inside each `<noscript>` becomes the one text node a
/// scripting browser has there: the element keeps its attributes, its first child is text holding the
/// markup, so `noscript.textContent` reads markup and a query inside one finds no element (D218).
fn noscript_text(doc: &mut blitz_dom::BaseDocument) {
    let Some(root) = doc.try_root_element() else {
        return;
    };
    let found: Vec<blitz_dom::NodeId> =
        blitz_dom::traversal::TreeTraverser::new_with_root(doc, root.id)
            .filter(|&id| {
                doc.get_node(id)
                    .and_then(|n| n.element_data())
                    .is_some_and(|el| &*el.name.local == "noscript")
            })
            .collect();
    for id in found {
        let markup = {
            let Some(node) = doc.get_node(id) else {
                continue;
            };
            node.children
                .iter()
                .filter_map(|&child| doc.get_node(child))
                .map(|child| match &child.data {
                    blitz_dom::NodeData::Text(data) => data.content.clone(),
                    blitz_dom::NodeData::Comment { contents } => unescape_markup(contents),
                    _ => child.outer_html(),
                })
                .collect::<String>()
        };
        if markup.is_empty() {
            continue;
        }
        let text = doc.mutate().create_text_node(&markup);
        doc.mutate().remove_and_drop_all_children(id);
        doc.mutate().append_children(id, &[text]);
    }
}

/// One iframe budget for the whole page: every sub-document reserves its nodes and adds its rendered
/// text here, so nested frames cannot each spend the full per-document cap. The main document keeps
/// its own caps; a frame that would pass the page budget stays empty instead.
struct PageBudget {
    /// The node cap this page's frames share. The production path uses [`depth::MAX_NODES`]; the
    /// doc-hidden document builder can set a small one for a test.
    node_limit: usize,
    nodes: AtomicUsize,
    text: AtomicUsize,
}

impl PageBudget {
    fn with_node_limit(node_limit: usize) -> Self {
        Self {
            node_limit,
            nodes: AtomicUsize::new(0),
            text: AtomicUsize::new(0),
        }
    }

    /// Reserve `amount` nodes, or fail when the page would pass its node budget.
    fn reserve_nodes(&self, amount: usize) -> bool {
        let previous = self.nodes.fetch_add(amount, Ordering::SeqCst);
        if previous.saturating_add(amount) > self.node_limit {
            self.nodes.fetch_sub(amount, Ordering::SeqCst);
            false
        } else {
            true
        }
    }

    fn release_nodes(&self, amount: usize) {
        self.nodes.fetch_sub(amount, Ordering::SeqCst);
    }

    /// Add `amount` rendered text bytes, or fail when the page would pass [`depth::MAX_TEXT_BYTES`].
    fn take_text(&self, amount: usize) -> bool {
        let previous = self.text.fetch_add(amount, Ordering::SeqCst);
        if previous.saturating_add(amount) > depth::MAX_TEXT_BYTES {
            self.text.fetch_sub(amount, Ordering::SeqCst);
            false
        } else {
            true
        }
    }
}

/// Give the page budget back the difference between the main document's scan reservation and the tree it
/// actually built. Frames were parsed while the reservation stood, so this can only free room, never take
/// it from them.
fn adjust_main_budget(budget: &PageBudget, reserved: usize, doc: &blitz_dom::BaseDocument) {
    let actual = depth::measure(doc).nodes;
    if actual < reserved {
        budget.release_nodes(reserved - actual);
    } else if actual > reserved {
        let _ = budget.reserve_nodes(actual - reserved);
    }
}

/// The main document's share of the page budget, held on the `PageDoc` until its scripts have run
/// (F019 step 2): the budget, the nodes the markup scan reserved from it, and whether that reservation
/// was taken, so [`adjust_main_budget`] runs where the scripts do.
pub(crate) struct MainBudget {
    pub(crate) budget: Arc<PageBudget>,
    pub(crate) reserved: usize,
    pub(crate) taken: bool,
}

/// The HTML provider blitz uses for sub-documents: an `<iframe srcdoc>` or fetched frame is parsed
/// through it, not through [`build_page`], so the page limits must be applied here too. It adds the
/// inert-text sheet the iframe config lacks, refuses markup past the depth or node cap before it is
/// parsed, and shares one [`PageBudget`] through every frame depth.
#[derive(Clone)]
struct GuardedHtmlProvider {
    budget: Arc<PageBudget>,
}

impl blitz_dom::HtmlParserProvider for GuardedHtmlProvider {
    fn parse_inner_html<'m, 'doc>(
        &self,
        mutr: &'m mut blitz_dom::DocumentMutator<'doc>,
        element_id: blitz_dom::NodeId,
        html: &str,
    ) {
        blitz_html::HtmlProvider.parse_inner_html(mutr, element_id, html);
    }

    fn parse_document(
        &self,
        html: &str,
        mut config: DocumentConfig,
    ) -> Box<dyn blitz_dom::Document> {
        // D218: a frame's `<noscript>` is text before the parse, as the page's is.
        let prepared = noscript_text_markup(html);
        let has_noscript = matches!(prepared, std::borrow::Cow::Owned(_));
        let html = prepared.as_ref();
        config.ua_stylesheets.push(inert_text_ua_sheet());
        let scanned = depth::scan(html);
        if scanned.depth > depth::MAX_DEPTH || scanned.nodes > depth::MAX_NODES {
            return Box::new(HtmlDocument::from_html("", config));
        }
        // Reserve before parsing: nested frames are parsed inside this call, and they must see the
        // nodes this subtree is about to spend. The scan is an upper bound, so a page that passes the
        // reservation cannot pass MAX_NODES once the tree is measured.
        let reserved = scanned.nodes.saturating_add(depth::IMPLIED);
        if !self.budget.reserve_nodes(reserved) {
            return Box::new(HtmlDocument::from_html("", config));
        }
        let mut doc = HtmlDocument::from_html(html, config);
        // The comment carrier the pre-pass left becomes the text node a scripting browser has.
        if has_noscript {
            noscript_text(&mut doc);
        }
        let built = depth::measure(&doc);
        if depth::over_limit(&built).is_some() || !self.budget.take_text(built.text) {
            self.budget.release_nodes(reserved);
            return Box::new(HtmlDocument::from_html("", DocumentConfig::default()));
        }
        // The scan over-counts; give back what the real tree did not use.
        if built.nodes < reserved {
            self.budget.release_nodes(reserved - built.nodes);
        } else if built.nodes > reserved {
            // Cannot happen (the scan is an upper bound), but never let the budget under-count.
            self.budget.reserve_nodes(built.nodes - reserved);
        }
        Box::new(doc)
    }
}

/// A document's `<base href>`, resolved against the page URL and installed as the base blitz joins
/// every relative URL against (`doc.base_url()`), which is what the link and form call sites and the
/// resource loader read. The first `<base>` with an `href` in tree order wins; an empty `href` keeps
/// the page URL; a base that does not resolve to an http(s) URL (a `javascript:` or `data:` one) is
/// ignored, as a browser ignores it; nothing is fetched for the base itself. Only a base on the
/// page's own origin is taken: blitz keeps one URL for the page and its base, and that URL is the
/// origin every meow-js check reads, so a cross-origin (CDN) base would hand the page another site's
/// storage, cookies and `window.name` (KNOWN_ISSUES).
fn install_base_href(doc: &mut HtmlDocument, page: &str) {
    let Ok(page_url) = url::Url::parse(page) else {
        return;
    };
    let base = doc
        .query_selector("base[href]")
        .ok()
        .flatten()
        .and_then(|id| doc.get_node(id))
        .and_then(|node| node.element_data())
        .and_then(|el| el.attr(LocalName::from("href")))
        .filter(|href| !href.is_empty())
        .and_then(|href| page_url.join(href).ok());
    if let Some(base) = base
        && matches!(base.scheme(), "http" | "https")
        && base.origin() == page_url.origin()
    {
        doc.set_base_url(base.as_str());
    }
}

thread_local! {
    /// The window thread's font collection: made on its first page and handed to every document after
    /// it, so the fontconfig scan of the installed fonts is paid once per window instead of once per
    /// page. One per thread, never one per process: blitz calls `source_cache.make_shared()` but leaves
    /// `collection.make_shared()` off, so a collection's query caches are `&mut self` state that two
    /// threads must not share.
    static FONT_CTX: OnceCell<FontContext> = const { OnceCell::new() };
    /// How many collections this thread has built: the seam [`font_context_builds`] reads.
    static FONT_CTX_BUILDS: Cell<usize> = const { Cell::new(0) };
}

/// The collection this thread's documents are built with: the system font list, unshared, with the
/// bundled bullet glyph registered — what blitz builds for a document whose config carries none. A
/// clone costs microseconds and shares the scan, so all a page keeps to itself is its own `@font-face`
/// registrations.
fn page_font_ctx() -> FontContext {
    FONT_CTX.with(|cell| {
        cell.get_or_init(|| {
            FONT_CTX_BUILDS.with(|built| built.set(built.get() + 1));
            let mut ctx = FontContext::default();
            let bullet: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(blitz_dom::BULLET_FONT);
            ctx.collection.register_fonts(Blob::new(bullet), None);
            ctx
        })
        .clone()
    })
}

/// How many font collections this thread has built: one, for its first page, and none after that.
/// A test seam, not a browser path.
#[doc(hidden)]
pub fn font_context_builds() -> usize {
    FONT_CTX_BUILDS.with(Cell::get)
}

/// The one document config every page of a window is built with: the same providers, base and shell.
/// `budget` is this page's iframe budget; the main document reserves into it before parsing too.
fn page_config(
    base: Option<&str>,
    shell: Option<Arc<dyn ShellProvider>>,
    budget: Arc<PageBudget>,
    policy: Option<meow_net::ScriptPolicy>,
) -> DocumentConfig {
    DocumentConfig {
        // file:// sub-resources are served only when the document itself is a local file.
        net_provider: Some(Arc::new(MeowNetProvider::with_policy(
            base.unwrap_or_default(),
            policy,
        ))),
        base_url: base.map(str::to_owned),
        shell_provider: shell,
        // Without it `innerHTML = ...` parses nothing; sub-documents share this page's iframe budget.
        html_parser_provider: Some(Arc::new(GuardedHtmlProvider { budget })),
        // The default sheet plus the one that makes the text cap's exemption true (efc3ebc review 1).
        ua_stylesheets: vec![UserAgentStylesheet::default_sheet(), inert_text_ua_sheet()],
        // F016: the window thread's one font collection, so a navigation, a restored tab and an
        // `<iframe>` reuse the system font scan instead of each rebuilding it.
        font_ctx: Some(page_font_ctx()),
        ..DocumentConfig::default()
    }
}

/// [`build_document`] keeping the page's JavaScript engine alive for events and timers (D27).
pub fn build_page(
    html: &str,
    target: &str,
    shell: Option<Arc<dyn ShellProvider>>,
) -> page::PageDoc {
    build_page_with_policy(html, target, shell, None)
}

/// [`build_page`] with the document's scripts still due: the same document, engine, policy and budget,
/// with [`page::PageDoc::run_scripts`] left to run them, so what they change — a title, a tree past a
/// limit, a load-time navigation — appears then, not at the build. A window paints the page first and
/// runs the scripts on its next turn; a caller that wants the scripted page [`build_page`] hands out
/// gets it by calling `run_scripts` itself.
pub fn build_page_unscripted(
    html: &str,
    target: &str,
    shell: Option<Arc<dyn ShellProvider>>,
) -> page::PageDoc {
    build_page_with_referrer_unscripted(
        html,
        target,
        shell,
        None,
        None,
        new_window_name(),
        "UTF-8",
        None,
        None,
    )
}

/// [`build_page`] with the document's `Content-Security-Policy` (S13): every script this build would run
/// is held to it, and so is any script the page adds later. A policy the document declares in a
/// `<meta http-equiv>` is intersected with this one before the first script. `None` is a page whose
/// response carried no header, which behaves exactly as it did before there was a policy to ask.
pub fn build_page_with_policy(
    html: &str,
    target: &str,
    shell: Option<Arc<dyn ShellProvider>>,
    policy: Option<&meow_net::ScriptPolicy>,
) -> page::PageDoc {
    build_page_with_referrer(
        html,
        target,
        shell,
        policy,
        None,
        new_window_name(),
        "UTF-8",
        None,
        None,
    )
}

/// [`build_page_with_policy`] with the tab's `window.name` cell: the engine reads the cell at load
/// (before the first script) and writes every `window.name = …` back into it, so the shell can hand
/// the same cell to the next document this tab shows. `charset` is the encoding the response's body
/// was decoded with — what `document.characterSet` reports — and `content_type` the MIME type
/// `document.contentType` does; a document no response stands behind is UTF-8 and `text/html`.
#[allow(clippy::too_many_arguments)]
pub fn build_page_named(
    html: &str,
    target: &str,
    shell: Option<Arc<dyn ShellProvider>>,
    policy: Option<&meow_net::ScriptPolicy>,
    window_name: WindowName,
    charset: &str,
    content_type: Option<&str>,
    last_modified: Option<&str>,
) -> page::PageDoc {
    build_page_with_referrer(
        html,
        target,
        shell,
        policy,
        None,
        window_name,
        charset,
        content_type,
        last_modified,
    )
}

/// [`build_page_with_referrer`] with the document's scripts still due: the same document, engine,
/// policy and budget, with [`page::PageDoc::run_scripts`] left to run the scripts. It is the window's
/// build (F019 steps 3 and 4): the first frame paints the parsed page and the window runs the scripts
/// on its next turn. A caller that wants the scripted page [`build_page_with_referrer`] hands out
/// calls `run_scripts` itself.
#[allow(clippy::too_many_arguments)]
pub fn build_page_with_referrer_unscripted(
    html: &str,
    target: &str,
    shell: Option<Arc<dyn ShellProvider>>,
    policy: Option<&meow_net::ScriptPolicy>,
    referrer: Option<&str>,
    window_name: WindowName,
    charset: &str,
    content_type: Option<&str>,
    last_modified: Option<&str>,
) -> page::PageDoc {
    build_page_with_policy_and_budget(
        html,
        target,
        shell,
        policy,
        referrer,
        depth::MAX_NODES,
        window_name,
        charset,
        content_type,
        last_modified,
    )
}

/// [`build_page_with_policy`], with the URL of the page whose link led here: the document's scripts
/// read it as `document.referrer`. `None` for a typed address, a bookmark, a history move or a
/// restored tab, all of which read "". A script never chooses it; the shell passes in the navigation's
/// initiator. `window_name` is the tab's cell ([`build_page_named`]).
#[allow(clippy::too_many_arguments)]
pub fn build_page_with_referrer(
    html: &str,
    target: &str,
    shell: Option<Arc<dyn ShellProvider>>,
    policy: Option<&meow_net::ScriptPolicy>,
    referrer: Option<&str>,
    window_name: WindowName,
    charset: &str,
    content_type: Option<&str>,
    last_modified: Option<&str>,
) -> page::PageDoc {
    let mut page = build_page_with_referrer_unscripted(
        html,
        target,
        shell,
        policy,
        referrer,
        window_name,
        charset,
        content_type,
        last_modified,
    );
    page.run_scripts();
    page
}

/// Build a document with a small iframe node budget. A test seam, not a browser path: production pages
/// call [`build_page`]/[`build_page_with_policy`] with [`depth::MAX_NODES`].
#[doc(hidden)]
pub fn build_document_with_node_budget(
    html: &str,
    target: &str,
    shell: Option<Arc<dyn ShellProvider>>,
    node_limit: usize,
) -> HtmlDocument {
    let mut page = build_page_with_policy_and_budget(
        html,
        target,
        shell,
        None,
        None,
        node_limit,
        new_window_name(),
        "UTF-8",
        None,
        None,
    );
    page.run_scripts();
    page.into_html()
}

#[allow(clippy::too_many_arguments)]
fn build_page_with_policy_and_budget(
    html: &str,
    target: &str,
    shell: Option<Arc<dyn ShellProvider>>,
    policy: Option<&meow_net::ScriptPolicy>,
    referrer: Option<&str>,
    node_limit: usize,
    window_name: WindowName,
    charset: &str,
    content_type: Option<&str>,
    last_modified: Option<&str>,
) -> page::PageDoc {
    // D218: a scripting browser has a `<noscript>`'s content as text, while blitz parses it as elements
    // and even fetches an `<img>` in it; the content is made text before the parse, so no element or
    // request is ever built for it. The borrow is unchanged when the page has no `<noscript>`, and the
    // tree walk below is skipped then.
    let prepared = noscript_text_markup(html);
    let has_noscript = matches!(prepared, std::borrow::Cow::Owned(_));
    let html = prepared.as_ref();
    let base = base_url(target);
    // One budget for the page: the main tree reserves into it before parsing, and every frame shares the
    // rest through the provider the document config hands to Blitz.
    let budget = Arc::new(PageBudget::with_node_limit(node_limit));
    // The document config is built twice on the refusal path (the page, then the refusal page), so it is
    // made in one place: the same providers, the same base, the same shell. The response's policy goes to
    // the net provider too, because `img-src` holds the images the document's markup names.
    let net_policy = policy.cloned();
    let config = || {
        page_config(
            base.as_deref(),
            shell.clone(),
            budget.clone(),
            net_policy.clone(),
        )
    };
    // P2-12: the page keeps a way to make the same config again, for the refusal page a timer or an event
    // may later swap in; without it that page had no base, provider or shell.
    let keeps_config = |page: page::PageDoc| {
        let (base, shell, budget, net_policy) = (
            base.clone(),
            shell.clone(),
            budget.clone(),
            net_policy.clone(),
        );
        page.with_config(Box::new(move || {
            page_config(
                base.as_deref(),
                shell.clone(),
                budget.clone(),
                net_policy.clone(),
            )
        }))
    };

    // S10: the cheap early exit, before the parse costs anything. It refuses absurd markup outright, and
    // the element count it bounds is what stops an O(N²) reconstruction from allocating the machine to
    // death (T2). It is not the guard any more: what it says is checked against the tree afterwards.
    let scanned = depth::scan(html);
    // The scan is an upper bound, so holding its count while the main tree parses leaves every frame the
    // rest of the page budget. The real tree gives the unused part back below.
    let main_reserved = scanned.nodes.saturating_add(depth::IMPLIED);
    let main_budgeted = budget.reserve_nodes(main_reserved);
    let refused = (scanned.depth > depth::MAX_DEPTH).then(|| depth::refusal(scanned.depth));
    let refused = refused.or_else(|| {
        (scanned.nodes > depth::MAX_NODES).then(|| depth::refusal_nodes(scanned.nodes))
    });
    let mut doc = match refused {
        Some(page) => HtmlDocument::from_html(&page, config()),
        None => HtmlDocument::from_html(html, config()),
    };
    // T2: the guard proper. The markup-only model was bypassed three times by a pattern it did not model,
    // so the tree the parser actually built is walked here — iteratively, before any style or layout pass
    // touches it — and a page past either limit is replaced by the refusal page.
    if let Some(page) = depth::over_limit(&depth::measure(&doc)) {
        doc = HtmlDocument::from_html(&page, config());
    }
    // The comment the pre-pass left in each `<noscript>` becomes the text node a scripting browser has,
    // before the policy is read, the scripts run and the first layout (D218).
    if has_noscript {
        noscript_text(&mut doc);
    }
    // A same-origin `<base href>` moves every relative URL the document names — links, form actions
    // and sub-resources — so it is installed after the parse, before the first style pass and before
    // the scripts, which read `document.baseURI`.
    if let Some(page) = base.as_deref() {
        install_base_href(&mut doc, page);
    }
    // The one JavaScript host: JavaScript starts here, fresh per document (every navigation and tab
    // builds its document here); the page's scripts run later, on the `PageDoc` (F019). Errors are
    // logged by meow-js, the page shows.
    // S13: a page may also declare its own policy in `<meta http-equiv>`; intersect it with the header
    // before the first script, so the document can only tighten what the response already set.
    let declared = page_script_policy(&doc);
    let effective = match (policy, declared.as_ref()) {
        (Some(header), Some(meta)) => Some(header.intersect(meta)),
        (Some(header), None) => Some(header.clone()),
        (None, Some(meta)) => Some(meta.clone()),
        (None, None) => None,
    };
    // S13: the page's own `<style>` blocks and `style=` attributes are ours to hold to the
    // element and attribute style lists before the first style pass; linked sheets are Blitz's
    // provider.
    if let Some(policy) = effective.as_ref() {
        refuse_inline_styles(&mut doc, policy);
    }
    // S11/B2: a load-time script that asks to navigate runs before the window installs its own
    // `LinkNav`, so the request has no queue to land in. Build against one of ours: it binds the
    // script's marks to the request exactly as the window's does, and `PageDoc` hands the queue over
    // once the window's is in place (KNOWN_ISSUES, M6). The scripts run later, on the `PageDoc`, so
    // the queue waits there with them.
    let queue = crate::interact::LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(queue.clone()));
    // The engine is prepared here and its scripts are left due (F019 steps 2 and 3): the window-free
    // entry points run them before they return, and the window paints first and runs them on its next
    // turn (`Shell::run_due_scripts`). Errors are logged by meow-js, the page shows.
    let js = meow_js::prepare(
        &doc,
        base.as_deref(),
        effective.as_ref(),
        window_name,
        referrer.unwrap_or(""),
        charset,
        content_type.unwrap_or("text/html"),
        last_modified.unwrap_or(""),
    );
    keeps_config(
        page::PageDoc::new(doc, js)
            .with_script_policy(effective)
            .with_due_scripts(
                queue,
                MainBudget {
                    budget: budget.clone(),
                    reserved: main_reserved,
                    taken: main_budgeted,
                },
            ),
    )
}

/// Redraw requests for resources requested while the document is parsed, which is before any
/// window exists: blitz-dom gives each request the shell provider current at that moment, and the
/// window's own provider is installed too late for them. This one forwards to the event loop; the
/// document id is only known once the document is built, so it is bound afterwards.
pub struct EarlyRedraw {
    proxy: OnceLock<BlitzShellProxy>,
    doc_id: AtomicUsize,
}

impl EarlyRedraw {
    pub fn new(proxy: BlitzShellProxy) -> Arc<Self> {
        Arc::new(Self {
            proxy: OnceLock::from(proxy),
            doc_id: AtomicUsize::new(0),
        })
    }

    /// Record the built document's id and ask for one redraw, covering any resource that arrived
    /// before the id was known.
    pub fn bind(&self, doc_id: usize) {
        self.doc_id.store(doc_id, Ordering::Release);
        self.request_redraw();
    }
}

impl ShellProvider for EarlyRedraw {
    fn request_redraw(&self) {
        if let Some(proxy) = self.proxy.get() {
            proxy.send_event(BlitzShellEvent::RequestRedraw {
                doc_id: self.doc_id.load(Ordering::Acquire),
            });
        }
    }
}

/// The tab label and window title: the page's `<title>` cleaned by [`meow_nav::display_title`],
/// else the host of `fallback` (its URL).
pub fn page_label(doc: &blitz_dom::BaseDocument, fallback: &str) -> String {
    let raw = doc
        .find_title_node()
        .map(|n| n.text_content())
        .unwrap_or_default();
    meow_nav::display_title(&raw, fallback)
}

/// Run a page's scripts if its build left them due, and answer the label it has now (F019 steps 3 and
/// 4): the load-time navigations the page queued are handed to `links` before the scripts run, the
/// scripts run, what they queued is handed over too, and the title is read again — a script may have
/// set it. The window calls this for every page whose scripts are due on its first turn after the
/// paint, so the label a tab, the window title and the history entry carry are the script's, never the
/// markup's.
pub fn run_scripts_and_label(
    page: &mut page::PageDoc,
    links: &crate::interact::LinkNav,
    fallback: &str,
) -> String {
    page.deliver_pending_navigation(links);
    page.run_scripts();
    page.deliver_pending_navigation(links);
    page_label(page, fallback)
}

/// How long the window lets a page's scripts run before it paints and takes input again (Heavy pages
/// run their scripts in slices): a script is never cut for it, so a page of short scripts runs a few at
/// a time and a long one still runs whole, but a page with many of them — bbc.com's fifty — no longer
/// holds the window for the length of all of them.
pub const SCRIPT_SLICE: Duration = Duration::from_millis(50);

/// [`run_scripts_and_label`] one slice at a time: run the page's due scripts for `slice`, hand
/// `links` what they queued, and answer the label the page has once they are over, or `None` while
/// scripts are left. A window calls this once a turn, painting and taking input between turns.
pub fn run_script_slice_and_label(
    page: &mut page::PageDoc,
    links: &crate::interact::LinkNav,
    fallback: &str,
    slice: Duration,
) -> Option<String> {
    page.deliver_pending_navigation(links);
    let done = page.run_script_slice(slice);
    page.deliver_pending_navigation(links);
    done.then(|| page_label(page, fallback))
}

/// The first valid `<meta http-equiv="refresh">` of `doc`, resolved against `base`.
pub fn page_refresh(doc: &blitz_dom::BaseDocument, base: &str) -> Option<meow_nav::Refresh> {
    let base = meow_nav::Url::parse(base).ok()?;
    doc.query_selector_all("meta[http-equiv]")
        .ok()?
        .into_iter()
        .filter_map(|id| doc.get_node(id)?.element_data())
        .filter(|e| {
            e.attr(blitz_dom::local_name!("http-equiv"))
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("refresh"))
        })
        .find_map(|e| meow_nav::parse_refresh(e.attr(blitz_dom::local_name!("content"))?, &base))
}

/// Every `<meta http-equiv="Content-Security-Policy">` this document declares, intersected into one
/// policy its scripts must also satisfy (CSP3 enforces all of them, not just the first). A missing
/// `content` adds no restriction; a meta whose directive names only sources this crate cannot judge
/// is an empty source list and restricts, as the header's does. No meta at all leaves today's
/// behaviour: no policy from the document.
/// S13: drop the document's own inline style that the policy refuses, before Blitz's first style pass:
/// a `<style>` block's text is removed (the element stays, as a browser keeps it while ignoring the
/// sheet) when `style-src-elem` refuses it, and a refused `style=` attribute is deleted when
/// `style-src-attr` refuses it. Linked stylesheets are loaded by Blitz's net provider and are not
/// covered here. The build calls this once, before the scripts run;
/// [`page::PageDoc::refuse_if_too_deep`] calls it again when a script has changed the tree, so a style
/// added after the parse is held to the same rule.
pub(crate) fn refuse_inline_styles(
    doc: &mut blitz_dom::BaseDocument,
    policy: &meow_net::ScriptPolicy,
) {
    let style_name = QualName::new(None, ns!(), LocalName::from("style"));
    let refused: Vec<_> = doc
        .query_selector_all("style")
        .unwrap_or_default()
        .into_iter()
        .filter(|id| {
            let nonce = doc
                .get_node(*id)
                .and_then(|node| node.attr(LocalName::from("nonce")).map(str::to_owned));
            !policy.allows_inline_style(nonce.as_deref())
        })
        .collect();
    let drop_attributes = !policy.allows_style_attribute();
    let styled: Vec<_> = if drop_attributes {
        doc.query_selector_all("[style]")
            .unwrap_or_default()
            .into_iter()
            .collect()
    } else {
        Vec::new()
    };
    if refused.is_empty() && styled.is_empty() {
        return;
    }
    let mut m = doc.mutate();
    for id in refused {
        m.remove_and_drop_all_children(id);
    }
    if drop_attributes {
        for id in styled {
            m.clear_attribute(id, style_name.clone());
        }
    }
}

fn page_script_policy(doc: &blitz_dom::BaseDocument) -> Option<meow_net::ScriptPolicy> {
    let mut combined: Option<meow_net::ScriptPolicy> = None;
    for meta in doc
        .query_selector_all("meta[http-equiv]")
        .ok()?
        .into_iter()
        .filter_map(|id| doc.get_node(id)?.element_data())
        .filter(|e| {
            e.attr(blitz_dom::local_name!("http-equiv"))
                .is_some_and(|v| v.trim().eq_ignore_ascii_case("Content-Security-Policy"))
        })
    {
        let Some(content) = meta.attr(blitz_dom::local_name!("content")) else {
            continue;
        };
        let policy = meow_net::ScriptPolicy::parse(content);
        if !policy.restricts() {
            continue;
        }
        combined = Some(match combined {
            Some(existing) => existing.intersect(&policy),
            None => policy,
        });
    }
    combined
}

/// What a new tab shows until something is entered.
pub const BLANK_PAGE: &str = "<!doctype html><title>New tab</title>\
    <body style=\"font-family:sans-serif;margin:48px\"><h1>New tab</h1><p>Type an address, then Enter.</p>";

#[cfg(test)]
mod tests {
    #[test]
    fn title_and_refresh_come_from_the_document() {
        let html = "<title>\n  A   <b>b</b>\n</title><meta http-equiv=Refresh content='2; url=/n'>";
        let doc = super::build_page(html, "https://e.test/d/", None);
        assert_eq!(super::page_label(&doc, "https://e.test/d/"), "A <b>b</b>");
        let r = super::page_refresh(&doc, "https://e.test/d/").expect("refresh");
        assert_eq!(r.url.as_str(), "https://e.test/n");
        assert_eq!(r.delay.as_secs(), 2);
        let none = super::build_page("<p>x", "https://e.test/", None);
        assert_eq!(
            super::page_label(&none, "https://www.e.test/x"),
            "www.e.test"
        );
        assert!(super::page_refresh(&none, "https://e.test/").is_none());
    }

    #[test]
    fn base_url_percent_encodes_path_specials() {
        let b = super::base_url("/tmp/a#b?c%d.html").unwrap();
        assert_eq!(b, "file:///tmp/a%23b%3Fc%25d.html");
    }

    /// The internal targets are not documents to fetch: `meow://start` and its siblings must get no
    /// base, or the page is built with a file origin under the working directory. A `file:` URL is
    /// taken as it is, and a plain path still becomes a file URL.
    #[test]
    fn base_url_takes_http_https_file_or_a_plain_path() {
        for target in [
            "meow://start",
            "meow://history",
            "meow://bookmarks",
            "meow://help",
        ] {
            assert_eq!(super::base_url(target), None, "{target}");
        }
        let file = "file:///tmp/page.html";
        assert_eq!(super::base_url(file).as_deref(), Some(file));
        let local = super::base_url("bench/pages/small.html").expect("a file URL");
        assert!(local.starts_with("file://"), "{local}");
        assert!(local.ends_with("/bench/pages/small.html"), "{local}");
    }

    /// fd56c7b review: a document may name more than one `<meta http-equiv=Content-Security-Policy>`;
    /// every one of them is a policy the document is held to, not only the first. A page whose second
    /// meta tightens the first must be restricted by both.
    #[test]
    fn every_meta_content_security_policy_restricts_the_document() {
        let html = "<meta http-equiv=\"Content-Security-Policy\" content=\"script-src *\">\
                    <meta http-equiv=\"Content-Security-Policy\" content=\"script-src 'none'\"><p>x";
        let doc = super::build_page(html, "https://e.test/", None);
        let policy = super::page_script_policy(&doc).expect("a policy");
        assert!(
            !policy.allows_external("https://e.test/", "https://cdn.test/x.js", None),
            "the second meta's `script-src 'none'` was ignored"
        );
    }

    /// A document Blitz parses as XML has no root when it declares no element, and `noscript_text` runs
    /// for any markup containing `<noscript`, even inside a comment. It used to unwrap the missing root
    /// and panic the window thread.
    #[test]
    fn a_noscript_scan_does_not_unwrap_a_missing_root() {
        let html = "<?xml version=\"1.0\"><!--<noscript>-->";
        let doc = super::build_page(html, "https://e.test/", None);
        assert!(
            doc.try_root_element().is_none(),
            "this payload built a root; switch the test to the XHTML doctype"
        );
        // The same payload as an iframe srcdoc takes the same parse path.
        let nested = "<!doctype html><iframe srcdoc=\"&lt;?xml version='1.0'&gt;\
                      &lt;!--&lt;noscript&gt;--&gt;\"></iframe>";
        let _ = super::build_page(nested, "https://e.test/", None);
    }

    /// F016: the window keeps one collection per thread and every document builds from a clone of it.
    /// A page's `@font-face` registers into that clone, so the next page must start without the family:
    /// were the clone ever shallow, one site's font would resolve in the next one's pages.
    #[test]
    fn a_pages_font_family_stays_in_its_own_document() {
        let mut page = super::page_font_ctx();
        assert!(
            page.collection.family_id("Bullet").is_some(),
            "the window's collection lacks the bundled bullet family, so markers lose their glyph"
        );
        let bullet: std::sync::Arc<dyn AsRef<[u8]> + Send + Sync> =
            std::sync::Arc::new(blitz_dom::BULLET_FONT);
        page.collection.register_fonts(
            parley::fontique::Blob::new(bullet),
            Some(parley::fontique::FontInfoOverride {
                family_name: Some("Leaked"),
                ..Default::default()
            }),
        );
        assert!(
            page.collection.family_id("Leaked").is_some(),
            "the document's own collection did not take the family, so the probe proves nothing"
        );
        let mut next = super::page_font_ctx();
        assert!(
            next.collection.family_id("Leaked").is_none(),
            "a page's font family reached the window's collection, so the next page inherits it"
        );
    }
}
