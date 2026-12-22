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

#[derive(Default)]
pub struct ResourceProtocolHandler {}

fn file(path: &str) -> Option<&'static [u8]> {
    Some(match path {
        "/config.css" => include_bytes!("../../../resources/config.css"),
        "/config.html" => include_bytes!("../../../resources/config.html"),
        "/newtab.css" => include_bytes!("../../../resources/newtab.css"),
        "/newtab.html" => include_bytes!("../../../resources/newtab.html"),
        "/preferences.html" => include_bytes!("../../../resources/preferences.html"),
        _ => return None,
    })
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
                *response.body.lock() = ResponseBody::Done(bytes.to_vec());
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
