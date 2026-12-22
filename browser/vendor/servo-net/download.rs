//! meowrust: an answer that is a file and not a page. Upstream shows a page "Unknown content type" for one it cannot show,
//! and never looks at `Content-Disposition`. What is a file, and where it goes, the browser says: `src/downloads.rs`.

use std::pin::pin;
use std::sync::OnceLock;

use futures::future::abortable;
use futures::{Stream, StreamExt, stream};
use http::{HeaderMap, HeaderValue, StatusCode, header};
use hyper::body::Bytes;
use net_traits::http_status::HttpStatus;
use net_traits::request::{Initiator, Request};
use net_traits::response::{Response, ResponseBody, ResponseType};
use net_traits::{NetworkError, ResourceFetchTiming};
use servo_base::id::WebViewId;
use servo_url::ServoUrl;
use tokio::sync::mpsc::{Receiver, channel, unbounded_channel};

use crate::async_runtime::spawn_task;
use crate::fetch::methods::{Data, DoneChannel};

/// A file on its way.
pub struct Download {
    /// The tab that asked for it. It has no page if it was opened for the file.
    pub tab: Option<WebViewId>,
    pub url: ServoUrl,
    /// With the name that the link gave, if the site gave none.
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

/// What the link calls the file (`<a download="name">`), as a `Content-Disposition`. Not for the site.
pub(crate) fn take_name(request: &mut Request) -> Option<HeaderValue> {
    if request.initiator != Initiator::Download {
        return None;
    }
    request.headers.remove(header::CONTENT_DISPOSITION)
}

/// For what does not come over HTTP: a file that the page made itself. And for a download link that leads to no file, so that
/// the user hears of it.
pub(crate) fn begin_rest(
    request: &mut Request,
    response: &mut Response,
    done_chan: &mut DoneChannel,
) {
    let url = request.current_url();
    let link = request.initiator == Initiator::Download;
    let Some(downloads) = DOWNLOADS
        .get()
        .filter(|_| link || matches!(url.scheme(), "blob" | "data"))
    else {
        return;
    };
    let is_file = (downloads.is_file)(request, response);
    if !is_file && (!link || response.status == StatusCode::NO_CONTENT) {
        return;
    }
    let (sender, mut parts) = unbounded_channel();
    if !is_file {
        let why = response.get_network_error().cloned().unwrap_or_else(|| {
            NetworkError::ResourceLoadError(format!(
                "the site answered {}",
                response.status.raw_code()
            ))
        });
        let _ = sender.send(Data::Error(why));
    } else if let Some((_, arriving)) = done_chan.take() {
        parts = arriving;
    } else if let ResponseBody::Done(bytes) = &*response.actual_response().body.lock() {
        let _ = sender.send(Data::Payload(bytes.clone().into()));
        let _ = sender.send(Data::Done);
    }
    drop(sender);
    let body = stream::poll_fn(move |cx| {
        parts.poll_recv(cx).map(|part| match part {
            Some(Data::Payload(bytes)) => Some(Ok(bytes)),
            Some(Data::Done) => None,
            Some(Data::Error(why)) => Some(Err(why)),
            _ => Some(Err(NetworkError::DecompressionError)),
        })
    });
    let headers = response.actual_response().headers.clone();
    let name = take_name(request);
    downloads.begin(request.target_webview_id, url.clone(), headers, name, body);

    let mut nothing = Response::new(url, ResourceFetchTiming::new(request.timing_type()));
    nothing.status = HttpStatus::new(StatusCode::NO_CONTENT, vec![]);
    nothing.headers = no_store();
    *response = nothing.to_filtered(ResponseType::Basic);
    *done_chan = None;
}

impl Downloads {
    /// The transfer is its own from here on: the tab may go elsewhere, and nothing of the body is kept for the cache.
    pub(crate) fn begin(
        &self,
        tab: Option<WebViewId>,
        url: ServoUrl,
        mut headers: HeaderMap,
        name: Option<HeaderValue>,
        body: impl Stream<Item = Result<Bytes, NetworkError>> + Send + 'static,
    ) {
        let named = headers
            .get(header::CONTENT_DISPOSITION)
            .is_some_and(|value| value.as_bytes().windows(8).any(|part| part == b"filename"));
        if let Some(name) = name.filter(|_| !named) {
            headers.insert(header::CONTENT_DISPOSITION, name);
        }
        // Few places: a slow disk is to slow down the site, not to fill the memory.
        let (sender, receiver) = channel(32);
        let (transfer, handle) = abortable(async move {
            let mut body = pin!(body);
            loop {
                let part = match body.next().await {
                    Some(Ok(bytes)) => Data::Payload(bytes),
                    Some(Err(why)) => Data::Error(why),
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
