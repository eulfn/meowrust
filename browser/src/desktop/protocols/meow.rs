//! The pages that show what the user keeps: a new tab with the newest bookmarks, all bookmarks, and the history. They are
//! not under `servo:`, since a website without encryption may `fetch()` that. Ours, not servoshell's.

use std::future::{Future, ready};
use std::pin::Pin;

use headers::{ContentType, HeaderMapExt};
use meow_nav::view::escape;
use meow_profile::store::{BOOKMARKS_URL, HISTORY_URL, START_BOOKMARKS, START_URL, Store};
use net_traits::request::{Destination, RequestMode};
use servo::protocol_handler::{
    DoneChannel, FetchContext, NetworkError, ProtocolHandler, Request, ResourceFetchTiming,
    Response, ResponseBody,
};
use url::Url;

pub(crate) struct MeowProtocolHandler;

impl ProtocolHandler for MeowProtocolHandler {
    fn load(
        &self,
        request: &mut Request,
        _done_chan: &mut DoneChannel,
        _context: &FetchContext,
    ) -> Pin<Box<dyn Future<Output = Response> + Send>> {
        // Only as the page of a tab: not in a website's frame, and not as its script, picture or style sheet.
        let page = (request.mode == RequestMode::Navigate
            && request.destination == Destination::Document)
            .then(|| page(request.current_url().as_str(), &Store::new()))
            .flatten();
        let response = match page {
            Some(page) => {
                let timing = ResourceFetchTiming::new(request.timing_type());
                let mut response = Response::new(request.current_url(), timing);
                response.headers.typed_insert(ContentType::html());
                *response.body.lock() = ResponseBody::Done(page.into_bytes());
                response
            },
            None => Response::network_error(NetworkError::ResourceLoadError("No such page".into())),
        };
        Box::pin(ready(response))
    }
}

fn page(address: &str, store: &Store) -> Option<String> {
    Some(match address {
        START_URL => new_tab(&meow_nav::search_engine(), store),
        BOOKMARKS_URL => store.bookmarks_page(),
        HISTORY_URL => store.history_page(),
        _ => return None,
    })
}

/// Its search box asks the same engine as words typed in the address row. A form replaces its address's query, so what
/// the engine's address has there goes along as fields.
fn new_tab(engine: &Url, store: &Store) -> String {
    let fields: String = engine
        .query_pairs()
        .map(|(name, value)| {
            let (name, value) = (escape(&name), escape(&value));
            format!("\n      <input type=\"hidden\" name=\"{name}\" value=\"{value}\">")
        })
        .collect();
    let form = format!("\"{}\">{fields}", escape(engine.as_str()));
    let bookmarks: String = store
        .bookmarks()
        .iter()
        .rev()
        .take(START_BOOKMARKS)
        .map(|entry| {
            let (url, title) = (escape(&entry.url), escape(&entry.title));
            format!("<a href=\"{url}\">{title}</a>\n")
        })
        .collect();
    include_str!("../../../resources/newtab.html")
        .replace("\"SEARCH_ENGINE\">", &form)
        .replace("BOOKMARKS", &bookmarks)
}

#[test]
fn a_new_tab_searches_on_the_chosen_engine_and_links_the_newest_bookmarks() {
    let home = std::env::temp_dir().join(format!("meowrust-newtab-{}", std::process::id()));
    let store = Store::for_data_home(&home);
    for number in 0..=START_BOOKMARKS {
        store.bookmark(&format!("https://b{number}.test/"), "<b>\"&");
    }
    let engine = Url::parse("https://s.test/find?hl=en&x=\"a").unwrap();
    let page = new_tab(&engine, &store);
    std::fs::remove_dir_all(&home).unwrap();
    for part in [
        r#"<form action="https://s.test/find?hl=en&amp;x=%22a">"#,
        r#"name="hl" value="en""#,
        r#"name="x" value="&quot;a""#,
        r#"<a href="https://b8.test/">&lt;b&gt;&quot;&amp;</a>"#,
    ] {
        assert!(page.contains(part), "{part} in {page}");
    }
    assert!(!page.contains("https://b0.test/"), "{page}");
}
