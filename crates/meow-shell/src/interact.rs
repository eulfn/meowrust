//! M4: link clicks and keyboard scrolling, window-free. `main.rs` drains `LinkNav::take` on the
//! event loop and applies `scroll_for_key` to the document.

use std::sync::{Arc, Mutex};

use blitz_dom::BaseDocument;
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
}

impl NavigationProvider for LinkNav {
    fn navigate_to(&self, options: NavigationOptions) {
        // M5: form submissions. shortcut: GET forms also land here and are ignored with the rest.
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
