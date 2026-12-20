//! A form whose `method` is not `get`, `post` or `dialog` (`put`, `delete`, a typo) is sent the way a
//! browser sends it: as a GET, with the query built from the form as for `method=get`, whether a click
//! or a script submits it. `method=dialog` keeps its own path and navigates nowhere.

use std::sync::Arc;
use std::time::{Duration, Instant};

use blitz_dom::Document;
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::interact::LinkNav;

const DOC: &str = "https://forms.test/page";

/// Builds `page`, lets its scripts run one tick, and returns what navigation it queued, if any:
/// `(url, is a POST)`.
fn submitted(page: &str, click: bool) -> Option<(String, bool)> {
    let mut doc = build_page(page, DOC, None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    if click {
        let form = doc.get_element_by_id("f").expect("the form");
        let button = doc.get_element_by_id("b").expect("the button");
        doc.submit_form(form, button);
    } else {
        doc.tick(Instant::now() + Duration::from_secs(1));
    }
    links
        .take_last_for(doc.id())
        .map(|request| (request.url.to_string(), request.post.is_some()))
}

fn form(method: &str, script: bool) -> String {
    let submit = if script {
        "<script>setTimeout(function () { document.getElementById('f').requestSubmit(); }, 0);</script>"
    } else {
        ""
    };
    format!(
        "<!doctype html><form id=f action=\"/save?old=1\" method=\"{method}\">\
         <input name=q value=\"a b\"><button id=b>Go</button></form>{submit}"
    )
}

#[test]
fn a_click_sends_put_delete_and_unknown_methods_as_get() {
    for method in ["put", "delete", "PUT", "Delete", "patch", "bogus"] {
        let got = submitted(&form(method, false), true);
        assert_eq!(
            got,
            Some(("https://forms.test/save?q=a+b".to_owned(), false)),
            "{method}"
        );
    }
}

#[test]
fn a_script_sends_put_delete_and_unknown_methods_as_get() {
    for method in ["put", "delete", "PUT", "Delete", "patch", "bogus"] {
        let got = submitted(&form(method, true), false);
        assert_eq!(
            got,
            Some(("https://forms.test/save?q=a+b".to_owned(), false)),
            "{method}"
        );
    }
}

#[test]
fn a_dialog_form_navigates_nowhere() {
    assert_eq!(submitted(&form("dialog", false), true), None, "click");
    assert_eq!(submitted(&form("dialog", true), false), None, "script");
}
