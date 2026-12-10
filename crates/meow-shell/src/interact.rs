//! M4/M5: link clicks, form submits and keyboard scrolling, window-free. `main.rs` drains
//! `LinkNav::take` on the event loop and applies `scroll_for_key` to the document.

use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use blitz_dom::{BaseDocument, Document, NodeId, traversal::TreeTraverser};
use blitz_traits::events::{UiEvent, UiEventData};
use blitz_traits::navigation::{NavigationOptions, NavigationProvider};
use blitz_traits::net::{Body, EntryValue, FormData, Method};
use meow_nav::Url;
use winit::keyboard::KeyCode;

/// Line step of the arrow keys, in CSS px.
const LINE_PX: f64 = 40.0;

/// The default form encoding; a form's `enctype` overrides it.
const URLENCODED: &str = "application/x-www-form-urlencoded";
const MULTIPART: &str = "multipart/form-data";

/// A navigation the page asked for: a URL (a link or a GET form), or a form POST with its body
/// already encoded. `main.rs` sends a `post` one through `Navigator::submit` and a `None` one
/// through `Navigator::go`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavRequest {
    pub url: Url,
    /// `Some((content type, body))` for a POST, `None` for a GET.
    pub post: Option<(String, Vec<u8>)>,
}

/// Blitz calls `navigate_to` from inside event dispatch, so a navigation only queues the request
/// and wakes the event loop; the load happens there. Fragment-only links never get here (Blitz
/// scrolls).
#[derive(Clone)]
pub struct LinkNav {
    queue: Arc<Mutex<Vec<NavRequest>>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl LinkNav {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            queue: Arc::default(),
            wake: Arc::new(wake),
        }
    }

    /// The navigations requested since the last call, oldest first.
    pub fn take(&self) -> Vec<NavRequest> {
        std::mem::take(&mut *self.queue.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Only the most recent request since the last call; earlier ones are dropped.
    pub fn take_last(&self) -> Option<NavRequest> {
        self.take().pop()
    }
}

impl NavigationProvider for LinkNav {
    fn navigate_to(&self, options: NavigationOptions) {
        let request = if options.method == Method::GET {
            NavRequest {
                url: options.url,
                post: None,
            }
        } else if options.method == Method::POST {
            // GET forms arrive with `action?name=value` already built by Blitz; POST forms arrive
            // as the entry list, which this encodes into the body the form's enctype names.
            let (content_type, body) = form_body(&options);
            NavRequest {
                url: options.url,
                post: Some((content_type, body)),
            }
        } else {
            // PUT, DELETE and the rest have no form to send (KNOWN_ISSUES).
            eprintln!("meow-shell: ignoring {} {}", options.method, options.url);
            return;
        };
        self.queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(request);
        (self.wake)();
    }
}

/// The body of a form POST: `(content type, body)` for whatever the submit carried.
fn form_body(options: &NavigationOptions) -> (String, Vec<u8>) {
    let content_type = options.content_type.as_deref().unwrap_or(URLENCODED);
    match &options.document_resource {
        Body::Form(entries) => encode_form(content_type, entries),
        Body::Bytes(bytes) => (content_type.to_owned(), bytes.to_vec()),
        Body::Empty => (content_type.to_owned(), Vec::new()),
    }
}

/// Encodes a form's entries as the request body. `content_type` is the form's `enctype`:
/// `multipart/form-data` gets one part per entry, anything else is urlencoded (the HTML default).
/// Text fields only: a file entry would need a filename and the file's bytes, so it is left out.
pub fn encode_form(content_type: &str, entries: &FormData) -> (String, Vec<u8>) {
    let text = || {
        entries.0.iter().filter_map(|entry| match &entry.value {
            EntryValue::String(value) => Some((entry.name.as_str(), value.as_str())),
            _ => None,
        })
    };
    if content_type.to_ascii_lowercase().starts_with(MULTIPART) {
        let boundary = boundary();
        let mut body = String::new();
        for (name, value) in text() {
            body.push_str(&format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{value}\r\n",
                part_name(name)
            ));
        }
        body.push_str(&format!("--{boundary}--\r\n"));
        (
            format!("{MULTIPART}; boundary={boundary}"),
            body.into_bytes(),
        )
    } else {
        let mut body = String::new();
        url::form_urlencoded::Serializer::new(&mut body).extend_pairs(text());
        (URLENCODED.to_owned(), body.into_bytes())
    }
}

/// A multipart part's name cannot carry a quote or a line break; percent-escape them rather than
/// let a page-controlled name break the framing.
fn part_name(name: &str) -> String {
    name.replace('%', "%25")
        .replace('"', "%22")
        .replace(['\r', '\n'], " ")
}

/// A boundary for one request. Any value that does not appear in the entries is valid, so the
/// clock and the pid are enough to keep two submits in one run apart.
fn boundary() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("----meow{nanos:x}{:x}", std::process::id())
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Scroll {
    /// Lines (arrows): down is positive.
    Lines(i8),
    /// Viewports (PageUp/PageDown/Space): down is positive.
    Pages(i8),
    Top,
    Bottom,
}

pub fn scroll_for_key(key: KeyCode, shift: bool) -> Option<Scroll> {
    Some(match key {
        KeyCode::ArrowDown => Scroll::Lines(1),
        KeyCode::ArrowUp => Scroll::Lines(-1),
        KeyCode::PageDown => Scroll::Pages(1),
        KeyCode::PageUp => Scroll::Pages(-1),
        KeyCode::Space => Scroll::Pages(if shift { -1 } else { 1 }),
        KeyCode::Home => Scroll::Top,
        KeyCode::End => Scroll::Bottom,
        _ => return None,
    })
}

/// True when a key belongs to the page: a text field has focus (M5 will have them; an anchor or
/// the body focus does not count, or a clicked link would stop the arrows scrolling).
pub fn page_wants_keys(doc: &BaseDocument) -> bool {
    doc.get_focussed_node_id()
        .and_then(|id| doc.get_node(id))
        .and_then(|n| n.element_data())
        .is_some_and(|e| e.text_input_data().is_some())
}

/// Select every piece of the page's text (Ctrl+A), from the start of its first inline root to the end of
/// its last one — which is what `get_selected_text` then reads back, and what Ctrl+C copies. False when
/// there is nothing selected to select: nothing is laid out yet, or the page has no text.
///
/// A focused text field is not this: it selects its own text, so the caller hands the key to the page
/// ([`page_wants_keys`]) instead of calling this.
pub fn select_all_text(doc: &mut BaseDocument) -> bool {
    let roots: Vec<(NodeId, usize)> = TreeTraverser::new(doc)
        .filter_map(|id| inline_text_len(doc, id).map(|len| (id, len)))
        .collect();
    let Some(&(first, _)) = roots.first() else {
        return false;
    };
    let (last, end) = roots[roots.len() - 1];
    doc.set_text_selection(first, 0, last, end);
    true
}

/// The length of an inline root's layout text, which is what a selection offset counts bytes into;
/// `None` for any other node, and for a root whose text is empty (nothing to select there).
fn inline_text_len(doc: &BaseDocument, id: NodeId) -> Option<usize> {
    let layout = doc
        .get_node(id)?
        .element_data()?
        .inline_layout_data
        .as_ref()?;
    (!layout.text.is_empty()).then_some(layout.text.len())
}

/// Scroll the viewport; Blitz clamps to the document. `viewport_h` is in CSS px.
pub fn apply_scroll(doc: &mut BaseDocument, scroll: Scroll, viewport_h: f64) {
    let y = doc.viewport_scroll().y;
    let target = match scroll {
        Scroll::Lines(n) => y + f64::from(n) * LINE_PX,
        Scroll::Pages(n) => y + f64::from(n) * viewport_h * 0.9,
        Scroll::Top => 0.0,
        Scroll::Bottom => f64::MAX,
    };
    // `scroll_viewport_by` clamps (so the huge Bottom delta stops at the end) and its y is inverted.
    doc.scroll_viewport_by(0.0, -(target - y).clamp(-1e9, 1e9));
}

/// The link under `node` (the node itself or an ancestor `<a href>`), resolved against the page.
pub fn link_at(doc: &BaseDocument, node: NodeId) -> Option<Url> {
    let mut id = Some(node);
    while let Some(n) = id.and_then(|i| doc.get_node(i)) {
        if let Some(el) = n.element_data()
            && &*el.name.local == "a"
            && let Some(href) = el.attrs().iter().find(|a| &*a.name.local == "href")
        {
            return doc.url().join(&href.value).ok();
        }
        id = n.parent;
    }
    None
}

/// The link the pointer is over.
pub fn hovered_link(doc: &BaseDocument) -> Option<Url> {
    link_at(doc, doc.get_hover_node_id()?)
}

/// The elements Tab walks, in document order. Blitz decides what accepts focus
/// (`ElementData::is_focussable`: `<a>`/`<area>` with an `href`, `<button>`, `<input>`, `<select>`,
/// `<textarea>`, `<summary>`, and anything with a non-negative `tabindex` — but nothing disabled).
pub fn focusables(doc: &BaseDocument) -> Vec<NodeId> {
    TreeTraverser::new(doc)
        .filter(|id| doc.get_node(*id).is_some_and(|node| node.is_focussable()))
        .collect()
}

/// Tab (`back` = false) or Shift+Tab: move the focus to the next, or previous, focusable element in
/// document order, which is what makes `:focus` (and `:focus-within`) style the element Blitz holds.
/// With nothing focused yet Tab starts at the first element and Shift+Tab at the last. `None` means
/// the walk ran past either end: focus stays where it was, as a browser hands it back to its own UI.
/// (Blitz's own `focus_next_node`/`focus_prev_node` wrap around the document instead, so this walks
/// the list itself and moves the focus with `set_focus_to`, which is the same state change plus the
/// focus/blur events.)
pub fn focus_step(doc: &mut BaseDocument, back: bool) -> Option<NodeId> {
    let all = focusables(doc);
    // Blitz reports the root element as "the focused node" while nothing is focused, so a current
    // focus that is not in this list means "start at the end Tab starts at".
    let current = doc
        .get_focussed_node_id()
        .and_then(|id| all.iter().position(|candidate| *candidate == id));
    let target = match current {
        None if back => *all.last()?,
        None => *all.first()?,
        Some(at) if back => *all.get(at.checked_sub(1)?)?,
        Some(at) => *all.get(at + 1)?,
    };
    doc.set_focus_to(target).then_some(target)
}

/// What Enter, or Space, on the focused element asks the shell to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Activation {
    /// Follow this link. The shell owns the `Navigator`, so it loads it with `Navigator::go`.
    Link(Url),
    /// A button was clicked here. Whatever it does (a form submit) travels the usual `LinkNav`
    /// queue, the same path a mouse click takes.
    Clicked,
    /// Nothing to activate: Space falls through to scrolling and Enter does nothing.
    None,
}

/// Enter (`space` = false) or Space on the focused element: a focused link is followed (Enter only —
/// Space scrolls a page, in this browser as in others), a focused button is clicked. The click is
/// the pointer sequence a mouse click sends, so Blitz's own activation is what runs: a form submit
/// reaches the navigation provider, exactly as it does for the pointer.
pub fn activate(doc: &mut BaseDocument, space: bool) -> Activation {
    let Some(id) = doc.get_focussed_node_id() else {
        return Activation::None;
    };
    if !space && let Some(url) = link_at(doc, id) {
        return Activation::Link(url);
    }
    if !is_button(doc, id) {
        return Activation::None;
    }
    let Some(event) = doc
        .get_node(id)
        .map(|node| node.synthetic_click_event_data(Default::default()))
    else {
        return Activation::None;
    };
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
    Activation::Clicked
}

/// A `<button>`, or an `<input>` that acts as one (`submit`, `button`, `reset`, `image`): the
/// elements Space and Enter activate. A checkbox or radio is a form field Tab reaches but neither
/// key toggles here yet (KNOWN_ISSUES).
fn is_button(doc: &BaseDocument, id: NodeId) -> bool {
    let Some(el) = doc.get_node(id).and_then(|node| node.element_data()) else {
        return false;
    };
    match &*el.name.local {
        "button" => true,
        "input" => {
            let kind = el
                .attrs()
                .iter()
                .find(|attr| &*attr.name.local == "type")
                .map(|attr| attr.value.to_ascii_lowercase());
            matches!(
                kind.as_deref(),
                Some("submit" | "button" | "reset" | "image")
            )
        }
        _ => false,
    }
}
