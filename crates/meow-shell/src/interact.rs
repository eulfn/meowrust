//! M4: link clicks and keyboard scrolling, window-free. `main.rs` drains `LinkNav::take` on the
//! event loop and applies `scroll_for_key` to the document.

use std::sync::{Arc, Mutex};

use blitz_dom::{BaseDocument, NodeId};
use blitz_traits::navigation::{NavigationOptions, NavigationProvider};
use meow_nav::Url;
use winit::keyboard::KeyCode;

/// Line step of the arrow keys, in CSS px.
const LINE_PX: f64 = 40.0;

/// Blitz calls `navigate_to` from inside event dispatch, so a click only queues the URL and wakes
/// the event loop; the load happens there. Fragment-only links never get here (Blitz scrolls).
#[derive(Clone)]
pub struct LinkNav {
    queue: Arc<Mutex<Vec<Url>>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl LinkNav {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            queue: Arc::default(),
            wake: Arc::new(wake),
        }
    }

    /// The links clicked since the last call, oldest first.
    pub fn take(&self) -> Vec<Url> {
        std::mem::take(&mut *self.queue.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Only the most recent click since the last call; earlier ones are dropped.
    pub fn take_last(&self) -> Option<Url> {
        self.take().pop()
    }
}

impl NavigationProvider for LinkNav {
    fn navigate_to(&self, options: NavigationOptions) {
        // GET forms arrive here with `action?name=value` already built by Blitz. POST is dropped
        // until meow-net can send one (KNOWN_ISSUES).
        if options.method != blitz_traits::net::Method::GET {
            eprintln!("meow-shell: ignoring {} {}", options.method, options.url);
            return;
        }
        self.queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(options.url);
        (self.wake)();
    }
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
