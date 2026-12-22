//! The tabs of the last run, and this run's for the next. Ours, not servoshell's.

use std::cell::RefCell;
use std::fs::File;

use meow_profile::session::Session;
use url::Url;

pub(crate) struct SavedTabs {
    session: Session,
    /// What the file holds, so that it is written only when that changes.
    written: RefCell<(Vec<String>, usize)>,
    /// Ours for as long as the browser runs.
    _lock: File,
}

impl SavedTabs {
    /// `None` when another browser has this profile open: that one's tabs are neither opened nor written over.
    pub(crate) fn open() -> Option<Self> {
        let mut session = Session::new();
        let _lock = session.try_own()?;
        Some(Self {
            session,
            written: Default::default(),
            _lock,
        })
    }

    /// The last run's tabs and which of them was in front. None was, if a start page was there, or if that run did
    /// not end well: the page it showed may be what ended it.
    pub(crate) fn last_run(&self) -> (Vec<Url>, Option<usize>) {
        let unclean = self.session.was_unclean();
        self.session.mark_running();
        let urls: Vec<_> = self.session.load();
        let front = Some(self.session.front()).filter(|front| !unclean && *front < urls.len());
        (urls.iter().flat_map(|url| Url::parse(url)).collect(), front)
    }

    /// Writes down the open tabs, each with whether it is in front. Only web pages come back: a file or a page of the
    /// browser's own does not, and a password in an address stays out of the file.
    pub(crate) fn save(&self, tabs: impl Iterator<Item = (Url, bool)>) {
        let mut urls = Vec::new();
        let mut front = usize::MAX;
        for (url, in_front) in tabs.filter(|(url, _)| matches!(url.scheme(), "http" | "https")) {
            if in_front {
                front = urls.len();
            }
            urls.push(meow_nav::without_userinfo(url).into());
        }
        let tabs = (urls, front);
        if *self.written.borrow() != tabs {
            self.session.save_front(&tabs.0, tabs.1);
            self.written.replace(tabs);
        }
    }

    /// The browser ends in good order.
    pub(crate) fn close(&self) {
        self.session.mark_clean();
    }
}
