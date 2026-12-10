//! The document the window shows. Kept out of `main.rs` so a test can build it without a window.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

pub mod interact;
pub mod nav;

use blitz_dom::DocumentConfig;
use blitz_html::HtmlDocument;
use blitz_shell::{BlitzShellEvent, BlitzShellProxy};
use blitz_traits::shell::ShellProvider;
use meow_net::MeowNetProvider;

/// R32: the URL relative references in the page resolve against. http(s) targets are their own
/// base; anything else is a local path, made absolute.
pub fn base_url(target: &str) -> Option<String> {
    let is_http = ["http://", "https://"].iter().any(|scheme| {
        target
            .get(..scheme.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
    });
    if is_http {
        return Some(target.to_owned());
    }
    // shortcut: a path containing `?` or `#` is parsed as a query/fragment; percent-encode when
    // such a file name shows up.
    let path = std::path::absolute(target).ok()?;
    Some(format!("file://{}", path.display()))
}

/// Build the page's document with sub-resources fetched through `MeowNetProvider`.
/// `shell` receives the redraw requests of resources that arrive after the first paint.
pub fn build_document(
    html: &str,
    target: &str,
    shell: Option<Arc<dyn ShellProvider>>,
) -> HtmlDocument {
    let base = base_url(target);
    HtmlDocument::from_html(
        html,
        DocumentConfig {
            // file:// sub-resources are served only when the document itself is a local file.
            net_provider: Some(Arc::new(MeowNetProvider::new_for(
                base.as_deref().unwrap_or_default(),
            ))),
            base_url: base,
            shell_provider: shell,
            ..DocumentConfig::default()
        },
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
