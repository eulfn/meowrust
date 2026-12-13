//! S10 of the batch 3 security review: a page nested tens of thousands of elements deep aborted the
//! window thread with "has overflowed its stack". Building, styling and laying out a tree recurse per
//! level (blitz/stylo/parley, not our code), so the shell has to refuse markup deeper than the stack can
//! take instead of handing it to the parser.
//!
//! The build runs on a thread with the window's own 256 MiB stack, exactly as `main.rs` does, so this is
//! the reviewer's probe rather than a smaller reproduction.

use std::sync::mpsc::channel;
use std::thread;
use std::time::Duration;

/// The window's worker stack (`meow-shell/src/main.rs`), so the case measured here is the case that ran.
const STACK: usize = 256 << 20;

/// Builds and lays out `html` on a 256 MiB thread and returns the document's title, which is where the
/// refusal says what happened (and carries the limit). The work is
/// the window path's (parse, then style and layout at the origin and again at a frame), because that is
/// where the recursion per level lives; a stack overflow aborts the whole test process, which is what
/// this case exists to stop happening.
fn build_on_the_window_stack(html: String) -> String {
    let (tx, rx) = channel();
    thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            let mut doc = meow_shell::build_document(&html, "http://127.0.0.1/deep", None);
            let mut viewport = doc.viewport().clone();
            viewport.window_size = (800, 600);
            doc.set_viewport(viewport);
            doc.resolve_at_time_origin();
            doc.resolve_at_frame_time();
            let text = doc
                .find_title_node()
                .map(|node| node.text_content())
                .unwrap_or_default();
            let _ = tx.send(text);
        })
        .expect("spawn the build thread");
    rx.recv_timeout(Duration::from_secs(300)).expect(
        "the build and layout finished: a stack overflow would have aborted the process instead",
    )
}

#[test]
fn a_page_with_more_text_than_the_layout_cap_is_refused() {
    // J3's other half: style and line breaking cost what the text costs (16 MiB in one unbroken run took
    // 81 s to lay out in a debug build, 1 MiB 5 s), and that pass runs on the window thread after the
    // scripts, where no budget reaches it. Past the cap the page is refused before the first layout.
    let html = format!(
        "<!doctype html><title>big</title><body><p>{}</p>",
        "x".repeat(3 << 20)
    );
    let page = meow_shell::build_page(&html, "http://127.0.0.1/big", None);
    let title = page
        .find_title_node()
        .map(|node| node.text_content())
        .unwrap_or_default();
    assert!(
        title.contains("too much text"),
        "a page over the text cap is refused, got {title:?}"
    );
    let reason = page
        .query_selector("#reason")
        .ok()
        .flatten()
        .and_then(|id| page.get_node(id))
        .map(|node| node.text_content())
        .unwrap_or_default();
    assert!(
        reason.contains("MiB"),
        "the refusal names its limit: {reason:?}"
    );
}

/// An `<iframe srcdoc>` is parsed by blitz itself as a sub-document, through the same provider this
/// crate installs. Before that provider guarded sub-documents, the iframe path skipped the depth,
/// node and text caps entirely: this markup is refused on the top-level path and built inside an
/// iframe. The sub-document must be refused (empty) instead.
#[test]
fn an_iframe_cannot_bypass_the_depth_cap() {
    use meow_shell::depth::{MAX_DEPTH, measure};
    let deep = format!(
        "{}x{}",
        "<span>".repeat(MAX_DEPTH + 2),
        "</span>".repeat(MAX_DEPTH + 2)
    );
    let html = format!("<!doctype html><body><iframe srcdoc='{deep}'></iframe>");
    let doc = meow_shell::build_document(&html, "http://127.0.0.1/iframe", None);
    let ids = doc.sub_document_node_ids();
    let id = ids.first().copied().expect("the iframe has a sub-document");
    let sub = doc
        .get_node(id)
        .expect("the iframe node")
        .subdoc()
        .expect("the iframe sub-document");
    let scored = measure(&sub.inner());
    assert!(
        scored.depth <= MAX_DEPTH,
        "an iframe built a {}-level tree past the {MAX_DEPTH}-level cap",
        scored.depth
    );
}

/// An iframe cap is one budget for the whole page, not one per sub-document: two frames just under the
/// page budget together must not both build. The second frame is refused (empty), while the first
/// keeps its tree. The small budget keeps this test from building a million nodes.
#[test]
fn iframe_node_budgets_are_shared_by_the_whole_page() {
    use meow_shell::depth::measure;
    let body = "<br>".repeat(600);
    let html = format!(
        "<!doctype html><body><iframe srcdoc='{body}'></iframe>\
         <iframe srcdoc='{body}'></iframe>"
    );
    let doc =
        meow_shell::build_document_with_node_budget(&html, "http://127.0.0.1/frames", None, 1000);
    let frames = doc.query_selector_all("iframe").expect("both iframes");
    let nodes: Vec<usize> = frames
        .iter()
        .map(|id| {
            let sub = doc
                .get_node(*id)
                .expect("the iframe node")
                .subdoc()
                .expect("the iframe sub-document");
            measure(&sub.inner()).nodes
        })
        .collect();
    assert_eq!(nodes.len(), 2, "both iframes attached a sub-document");
    assert!(
        nodes[0] > 600,
        "the first frame did not render: {} nodes",
        nodes[0]
    );
    assert!(
        nodes[1] < 10,
        "the second frame built {} nodes past the 1,000-node page budget",
        nodes[1]
    );
}

/// One frame of 600 nodes fits a 1,000-node page budget and keeps rendering.
#[test]
fn a_frame_within_the_page_budget_still_renders() {
    use meow_shell::depth::measure;
    let body = "<br>".repeat(600);
    let html = format!("<!doctype html><body><iframe srcdoc='{body}'></iframe>");
    let doc =
        meow_shell::build_document_with_node_budget(&html, "http://127.0.0.1/frame", None, 1000);
    let id = doc
        .query_selector("iframe")
        .expect("the iframe query")
        .expect("the iframe");
    let sub = doc
        .get_node(id)
        .expect("the iframe node")
        .subdoc()
        .expect("the iframe sub-document");
    let nodes = measure(&sub.inner()).nodes;
    assert!(nodes > 600, "the frame did not render: {nodes} nodes");
}

#[test]
fn a_page_under_the_text_cap_still_lays_its_text_out() {
    let text = "y".repeat(256 << 10);
    let html = format!("<!doctype html><title>fine</title><body><p id=p>{text}</p>");
    let mut page = meow_shell::build_page(&html, "http://127.0.0.1/fine", None);
    let mut viewport = page.viewport().clone();
    viewport.window_size = (800, 600);
    page.set_viewport(viewport);
    page.resolve_at_time_origin();
    let title = page
        .find_title_node()
        .map(|node| node.text_content())
        .unwrap_or_default();
    assert_eq!(title, "fine", "a page under the cap is not refused");
    let shown = page
        .query_selector("#p")
        .ok()
        .flatten()
        .and_then(|id| page.get_node(id))
        .map(|node| node.text_content())
        .unwrap_or_default();
    assert_eq!(shown.len(), text.len(), "its text is laid out, not dropped");
}

#[test]
fn a_page_nested_past_the_limit_is_refused_instead_of_aborting() {
    // The reviewer's probe: 20 000 nested `<div>` (about 100 KB) aborted the window thread on its own
    // 256 MiB stack. The shell must name the limit instead.
    let deep = "<div>".repeat(20_000);
    let text = build_on_the_window_stack(deep);
    assert!(
        text.contains("nests too deeply"),
        "a refused page says why: {text:?}"
    );
}

#[test]
fn the_refusal_names_the_limit_and_keeps_the_page_out_of_the_document() {
    // The refusal is a real document (the tab shows it), not an empty page and not a partial tree: it
    // names the limit, and it is the page's own markup that was refused rather than half of it parsed.
    let deep = format!("<title>deep</title>{}", "<div>".repeat(20_000));
    let text = build_on_the_window_stack(deep);
    assert!(text.contains("nests too deeply"), "{text:?}");
    assert!(
        text.contains(&meow_shell::depth::MAX_DEPTH.to_string()),
        "the message names the limit: {text:?}"
    );
}

/// f0dc329 review item 1: script, style, template and noscript hold text but the layout pass never
/// lays it out. A page whose JSON state or inline CSS is over the cap should still render.
#[test]
fn text_in_elements_that_are_never_laid_out_is_not_counted() {
    let payload = format!("/*{}*/", "x".repeat(800 << 10));
    let html = format!(
        "<!doctype html><title>small</title><script>{payload}</script><style>{payload}</style>\
         <template>{payload}</template><noscript>{payload}</noscript><p id=p>visible</p>"
    );
    let page = meow_shell::build_page(&html, "http://127.0.0.1/inert", None);
    let title = page
        .find_title_node()
        .map(|node| node.text_content())
        .unwrap_or_default();
    assert_eq!(title, "small", "inert text is not the page's visible text");
    let shown = page
        .query_selector("#p")
        .ok()
        .flatten()
        .and_then(|id| page.get_node(id))
        .map(|node| node.text_content())
        .unwrap_or_default();
    assert_eq!(shown, "visible", "the small visible text is still there");
}

/// efc3ebc review 1: the cap skips script/style/template/noscript text because layout never lays it
/// out — but blitz's UA `display: none` for them is not `!important`, so an author rule
/// (`script{display:block}`) could force a big inert body to lay out while the cap skipped it. A 30 MiB
/// `<script type=text/plain>` (under the body cap, no JS) would then freeze the window for minutes. The
/// shell's own UA sheet `!important`s them, so the exemption is true whatever the page asks.
#[test]
fn an_author_rule_cannot_lay_out_text_the_cap_skips() {
    let payload = "x".repeat((2 << 20) + 1);
    let html = format!(
        "<!doctype html><title>t</title><body><p id=p>visible</p>\
         <style>script,style,template,noscript{{display:block}}</style>\
         <script type=\"text/plain\">{payload}</script>\
         <template>t</template><noscript>n</noscript></body>"
    );
    let mut page = meow_shell::build_page(&html, "http://127.0.0.1/inert", None);
    let mut viewport = page.viewport().clone();
    viewport.window_size = (800, 600);
    page.set_viewport(viewport);
    page.resolve_at_time_origin();
    let title = page
        .find_title_node()
        .map(|node| node.text_content())
        .unwrap_or_default();
    assert_eq!(
        title, "t",
        "the page is not refused: its visible text is small"
    );
    for selector in ["script", "style", "template", "noscript"] {
        let id = page
            .query_selector(selector)
            .ok()
            .flatten()
            .unwrap_or_else(|| panic!("{selector} is in the page"));
        let shown = page
            .get_node(id)
            .and_then(|node| node.display_style())
            .map(|display| !display.is_none());
        assert_eq!(
            shown,
            Some(false),
            "{selector} is display:none whatever the page's CSS says"
        );
    }
}

/// 033ffbc review 5: an `<iframe srcdoc>` is a second document blitz parses itself, and the page limits
/// never looked at it. The sub-document must be held to the same depth bound as the page; otherwise the
/// iframe reaches styling and layout with the recursion the limits exist to stop.
#[test]
fn an_iframe_srcdoc_cannot_skip_the_page_limits() {
    let deep = format!(
        "{}DEEP{}",
        "<div>".repeat(meow_shell::depth::MAX_DEPTH + 1),
        "</div>".repeat(meow_shell::depth::MAX_DEPTH + 1)
    );
    let escaped = deep
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let html =
        format!("<!doctype html><title>frames</title><iframe srcdoc=\"{escaped}\"></iframe>");
    let (tx, rx) = channel();
    thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            let doc = meow_shell::build_document(&html, "http://127.0.0.1/frames", None);
            let depth = doc
                .query_selector("iframe")
                .ok()
                .flatten()
                .and_then(|id| doc.get_node(id))
                .and_then(|node| node.element_data())
                .and_then(|element| element.sub_doc_data())
                .map(|sub| {
                    let inner = sub.inner();
                    meow_shell::depth::measure(&inner).depth
                })
                .unwrap_or(0);
            let _ = tx.send(depth);
        })
        .expect("spawn the build thread");
    let depth = rx
        .recv_timeout(Duration::from_secs(300))
        .expect("the build finished: a stack overflow would have aborted the process instead");
    assert!(
        depth <= meow_shell::depth::MAX_DEPTH,
        "the iframe sub-document was built at depth {depth}, past MAX_DEPTH"
    );
}
