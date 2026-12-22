//! meowrust: `<a download>`. The file goes to the browser and not to the page: `download.rs` in servo-net.

use bytes::Bytes;
use content_security_policy::sandboxing_directive::SandboxingFlagSet;
use html5ever::local_name;
use http::{HeaderMap, HeaderValue, header};
use js::context::JSContext;
use net_traits::request::{
    CredentialsMode, Destination, Initiator, RequestBuilder, RequestId, RequestMode,
};
use net_traits::{FetchMetadata, NetworkError, ResourceFetchTiming};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

use crate::dom::bindings::inheritance::Castable;
use crate::dom::csp::{GlobalCspReporting, Violation};
use crate::dom::globalscope::GlobalScope;
use crate::dom::node::NodeTraits;
use crate::dom::types::Element;
use crate::fetch::fetch::RequestWithGlobalScope;
use crate::fetch::network_listener::FetchResponseListener;
use crate::url::ensure_blob_referenced_by_url_is_kept_alive;

/// <https://html.spec.whatwg.org/multipage/#downloading-hyperlinks>
///
/// `false` for a link to follow. That is also one to another site: a page may not call that site's page a file.
pub(crate) fn download_hyperlink(element: &Element) -> bool {
    let document = element.owner_document();
    let Some(name) = element.get_attribute_string_value(&local_name!("download")) else {
        return false;
    };
    let Some(url) = element
        .get_attribute_string_value(&local_name!("href"))
        .and_then(|href| document.encoding_parse_a_url(&href).ok())
    else {
        return false;
    };
    if url.scheme() != "data" && url.origin() != *document.origin().immutable() {
        return false;
    }
    if element.cannot_navigate() ||
        document.has_active_sandboxing_flag(
            SandboxingFlagSet::SANDBOXED_DOWNLOADS_BROWSING_CONTEXT_FLAG,
        )
    {
        return true;
    }

    // Only servo-net reads this header, which takes it off again.
    let name = utf8_percent_encode(&name, NON_ALPHANUMERIC);
    let mut headers = HeaderMap::new();
    if let Ok(name) = HeaderValue::from_str(&format!("attachment; filename*=UTF-8''{name}")) {
        headers.insert(header::CONTENT_DISPOSITION, name);
    }
    let global = document.window().as_global_scope();
    let request = RequestBuilder::new(
        global.webview_id(),
        ensure_blob_referenced_by_url_is_kept_alive(global, url),
        global.get_referrer(),
    )
    .initiator(Initiator::Download)
    // As for a link that is followed: what the page may load for itself does not limit it.
    .mode(RequestMode::Navigate)
    .destination(Destination::Document)
    .credentials_mode(CredentialsMode::Include)
    .with_global_scope(global)
    .headers(headers)
    // The user may leave the page before the site answers.
    .keep_alive(true);
    global.fetch(
        request,
        NothingForThePage,
        global.task_manager().networking_task_source().into(),
    );
    true
}

struct NothingForThePage;

impl FetchResponseListener for NothingForThePage {
    fn process_request_body(&mut self, _: &GlobalScope, _: RequestId) {}

    fn process_response(
        &mut self,
        _: &mut JSContext,
        _: &GlobalScope,
        _: RequestId,
        _: Result<FetchMetadata, NetworkError>,
    ) {
    }

    fn process_response_chunk(
        &mut self,
        _: &mut JSContext,
        _: &GlobalScope,
        _: RequestId,
        _: Bytes,
    ) {
    }

    fn process_response_eof(
        self,
        _: &mut JSContext,
        _: &GlobalScope,
        _: RequestId,
        _: Result<(), NetworkError>,
        _: ResourceFetchTiming,
    ) {
    }

    fn process_csp_violations(
        &mut self,
        cx: &mut JSContext,
        global: &GlobalScope,
        _: RequestId,
        violations: Vec<Violation>,
    ) {
        global.report_csp_violations(cx, violations, None, None);
    }
}
