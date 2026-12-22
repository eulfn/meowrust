//! meowrust: an answer that is a file and not a page. Upstream shows a page "Unknown content type" for one it cannot show,
//! and never looks at `Content-Disposition`. What is a file, and where it goes, the browser says: `src/downloads.rs`.

use std::io;
use std::pin::pin;
use std::sync::OnceLock;

use futures::future::abortable;
use futures::{Stream, StreamExt};
use http::{HeaderMap, HeaderValue, header};
use hyper::body::Bytes;
use net_traits::NetworkError;
use net_traits::request::Request;
use net_traits::response::Response;
use servo_base::id::WebViewId;
use servo_url::ServoUrl;
use tokio::sync::mpsc::{Receiver, channel};

use crate::async_runtime::spawn_task;
use crate::fetch::methods::Data;

/// A file on its way.
pub struct Download {
    /// The tab that asked for it. It has no page if it was opened for the file.
    pub tab: Option<WebViewId>,
    pub url: ServoUrl,
    pub headers: HeaderMap,
    /// `Data::Done` comes after the last byte. A body that ends without it is not whole.
    pub body: Receiver<Data>,
    /// Ends the transfer at once, also when the site is silent.
    pub stop: Box<dyn Fn() + Send>,
}

pub struct Downloads {
    pub is_file: fn(&Request, &Response) -> bool,
    pub start: Box<dyn Fn(Download) + Send + Sync>,
}

/// Set once by a browser that saves files.
pub static DOWNLOADS: OnceLock<Downloads> = OnceLock::new();

pub(crate) fn wanted(request: &Request, response: &Response) -> Option<&'static Downloads> {
    DOWNLOADS
        .get()
        .filter(|downloads| (downloads.is_file)(request, response))
}

impl Downloads {
    /// The transfer is its own from here on: the tab may go elsewhere, and nothing of the body is kept for the cache.
    pub(crate) fn begin(
        &self,
        tab: Option<WebViewId>,
        url: ServoUrl,
        headers: HeaderMap,
        body: impl Stream<Item = io::Result<Bytes>> + Send + 'static,
    ) {
        // Few places: a slow disk is to slow down the site, not to fill the memory.
        let (sender, receiver) = channel(32);
        let (transfer, handle) = abortable(async move {
            let mut body = pin!(body);
            loop {
                let part = match body.next().await {
                    Some(Ok(bytes)) => Data::Payload(bytes),
                    Some(Err(_)) => Data::Error(NetworkError::DecompressionError),
                    None => Data::Done,
                };
                let last = !matches!(part, Data::Payload(_));
                if sender.send(part).await.is_err() || last {
                    return;
                }
            }
        });
        spawn_task(transfer);
        (self.start)(Download {
            tab,
            url,
            headers,
            body: receiver,
            stop: Box::new(move || handle.abort()),
        });
    }
}

/// The headers of the answer the tab gets instead.
pub(crate) fn no_store() -> HeaderMap {
    HeaderMap::from_iter([(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))])
}
