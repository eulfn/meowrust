//! Where the user has been, written down for the history page. Ours, not servoshell's.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use meow_profile::store::Store;
use servo::{LoadStatus, WebView, WebViewId};
use url::Url;

/// How long an address has to stay before it is a visit. A page that only sends on to the next one is none, and the title
/// comes after the address.
const SETTLED: Duration = Duration::from_secs(1);

pub(crate) struct Visits {
    store: Store,
    /// Where each tab is.
    tabs: RefCell<HashMap<WebViewId, Visit>>,
    /// What was typed in the address row of a tab and has not been reached yet.
    typed: RefCell<HashMap<WebViewId, Url>>,
}

struct Visit {
    url: Url,
    since: Instant,
    typed: bool,
    written: bool,
}

impl Visits {
    pub(crate) fn new() -> Self {
        Self {
            store: Store::new(),
            tabs: Default::default(),
            typed: Default::default(),
        }
    }

    pub(crate) fn typed(&self, tab: WebViewId, url: Url) {
        self.typed.borrow_mut().insert(tab, url);
    }

    pub(crate) fn arrived(&self, tab: WebViewId, url: &Url) {
        let mut tabs = self.tabs.borrow_mut();
        if tabs.get(&tab).is_some_and(|visit| visit.url == *url) {
            return;
        }
        // A typed address is one the address row may complete by itself. Where another site sent the user on to is not.
        let typed = self.typed.borrow_mut().remove(&tab);
        let visit = Visit {
            since: Instant::now(),
            typed: typed.is_some_and(|typed| site(&typed) == site(url)),
            written: !matches!(url.scheme(), "http" | "https" | "file"),
            url: meow_nav::without_userinfo(url.clone()),
        };
        tabs.insert(tab, visit);
    }

    /// Writes down the visits that have settled. `page` gives the page of a tab that is still open.
    pub(crate) fn write(&self, page: impl Fn(WebViewId) -> Option<WebView>) {
        self.tabs.borrow_mut().retain(|tab, visit| {
            if visit.written || visit.since.elapsed() < SETTLED {
                return true;
            }
            let Some(page) = page(*tab) else {
                return false;
            };
            let title = page.page_title().unwrap_or_default();
            if title.is_empty() && page.load_status() != LoadStatus::Complete {
                return true;
            }
            let url = visit.url.as_str();
            let title = if title.is_empty() { url } else { &title };
            if visit.typed {
                self.store.record_typed(url, title);
            } else {
                self.store.record_visit(url, title);
            }
            visit.written = true;
            true
        });
    }
}

fn site(url: &Url) -> Option<&str> {
    let host = url.host_str()?;
    Some(host.strip_prefix("www.").unwrap_or(host))
}
