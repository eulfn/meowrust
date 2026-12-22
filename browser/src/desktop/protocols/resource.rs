/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! `resource:` serves the files of the built-in pages. They are part of the program, so an installed copy
//! needs no folder beside it.

use std::future::Future;
use std::pin::Pin;

use headers::{ContentType, HeaderMapExt};
use servo::protocol_handler::{
    DoneChannel, FetchContext, NetworkError, ProtocolHandler, Request, ResourceFetchTiming,
    Response, ResponseBody,
};
use url::Url;

#[derive(Default)]
pub struct ResourceProtocolHandler {}

fn file(path: &str) -> Option<Vec<u8>> {
    let bytes: &[u8] = match path {
        "/config.css" => include_bytes!("../../../resources/config.css"),
        "/config.html" => include_bytes!("../../../resources/config.html"),
        "/newtab.css" => include_bytes!("../../../resources/newtab.css"),
        "/newtab.html" => return Some(new_tab(&meow_nav::search_engine()).into_bytes()),
        "/preferences.html" => include_bytes!("../../../resources/preferences.html"),
        _ => return None,
    };
    Some(bytes.to_vec())
}

/// The new tab page. Its search box asks the same engine as words typed in the address row. A form replaces its
/// address's query, so what the engine's address has there goes along as fields.
fn new_tab(engine: &Url) -> String {
    let escape = |text: &str| text.replace('&', "&amp;").replace('"', "&quot;");
    let fields: String = engine
        .query_pairs()
        .map(|(name, value)| {
            let (name, value) = (escape(&name), escape(&value));
            format!("\n      <input type=\"hidden\" name=\"{name}\" value=\"{value}\">")
        })
        .collect();
    let form = format!("\"{}\">{fields}", escape(engine.as_str()));
    include_str!("../../../resources/newtab.html").replace("\"SEARCH_ENGINE\">", &form)
}

#[test]
fn the_new_tab_searches_on_the_chosen_engine() {
    let page = new_tab(&Url::parse("https://s.test/find?hl=en&x=\"a").unwrap());
    assert!(
        page.contains(r#"<form action="https://s.test/find?hl=en&amp;x=%22a">"#),
        "{page}"
    );
    assert!(page.contains(r#"name="hl" value="en""#), "{page}");
    assert!(page.contains(r#"name="x" value="&quot;a""#), "{page}");
}

impl ResourceProtocolHandler {
    pub fn response_for_path(
        request: &Request,
        path: &str,
    ) -> Pin<Box<dyn Future<Output = Response> + Send>> {
        let response = match file(path) {
            Some(bytes) => {
                let mut response = Response::new(
                    request.current_url(),
                    ResourceFetchTiming::new(request.timing_type()),
                );
                let mime = mime_guess::from_path(path).first_or_octet_stream();
                response.headers.typed_insert(ContentType::from(mime));
                *response.body.lock() = ResponseBody::Done(bytes);
                response
            },
            None => {
                Response::network_error(NetworkError::ResourceLoadError("Invalid path".to_owned()))
            },
        };
        Box::pin(std::future::ready(response))
    }
}

impl ProtocolHandler for ResourceProtocolHandler {
    fn load(
        &self,
        request: &mut Request,
        _done_chan: &mut DoneChannel,
        _context: &FetchContext,
    ) -> Pin<Box<dyn Future<Output = Response> + Send>> {
        // TODO: Check referrer.
        //       We unexpectedly get `NoReferrer` for all requests from the newtab page.
        let url = request.current_url();
        Self::response_for_path(request, url.path())
    }
}
