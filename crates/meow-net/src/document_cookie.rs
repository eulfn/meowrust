//! `document.cookie` on the jar a page's own requests use. The read is what a request to the document's
//! own URL would carry, less every `HttpOnly` cookie; the write goes through the rules a `Set-Cookie`
//! header from that URL goes through (public suffix, prefixes, `SameSite=None` without `Secure`, the
//! clobber restore, the per-site cap), plus the two a script alone is held to: it cannot set an
//! `HttpOnly` cookie, and it cannot replace one.

use super::{
    ACCEPTED_COOKIE_ORDER, CookieKey, SHARED_COOKIE_ORDER, accepted_agent, accepted_host, agent,
    cap_cookies, cap_key, cookie_persist, drop_insecure_none_cookies, drop_prefixed_cookies,
    drop_public_suffix_cookies, hop_cookie_snapshot, host_of, restore_clobbered_cookies,
};
use std::collections::VecDeque;
use std::sync::Mutex;

/// The longest string one `document.cookie` write may be, in bytes. A browser ignores a cookie whose
/// name and value pass 4096 bytes; the attributes ride along, so the whole string gets twice that. A
/// longer write is dropped before it is parsed, so a page cannot make each write cost what it likes.
pub const MAX_SCRIPT_COOKIE_BYTES: usize = 8192;

/// The jar a document's own requests use and the acceptance order that jar keeps: the shared one, or
/// the own agent of a server whose certificate the user accepted (a certificate failure is the one
/// error page the user may overrule). `None` for anything that is not an http(s) URL: an opaque
/// document has no cookies at all.
fn document_jar(doc_url: &str) -> Option<(ureq::Agent, &'static Mutex<VecDeque<CookieKey>>)> {
    let uri: ureq::http::Uri = doc_url.parse().ok()?;
    if !matches!(uri.scheme_str(), Some("http" | "https")) || uri.host().is_none() {
        return None;
    }
    Some(if accepted_host(doc_url) {
        (accepted_agent().clone(), &ACCEPTED_COOKIE_ORDER)
    } else {
        (agent().clone(), &SHARED_COOKIE_ORDER)
    })
}

/// Whether a request to `url` may carry a `Secure` cookie, by the jar's own rule: https, or a loopback
/// host, which `cookie_store` counts as secure too. Read the same way here, the page sees exactly the
/// `Secure` cookies its requests send.
pub(super) fn secure_context(uri: &ureq::http::Uri) -> bool {
    if uri.scheme_str() == Some("https") {
        return true;
    }
    let Some(host) = uri.host() else {
        return false;
    };
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    match bare.parse::<std::net::IpAddr>() {
        Ok(ip) => ip.is_loopback(),
        Err(_) => host.eq_ignore_ascii_case("localhost"),
    }
}

/// RFC 6265 5.1.4: whether a cookie filed under `cookie_path` is sent to a request for `request_path`.
fn path_matches(cookie_path: &str, request_path: &str) -> bool {
    if cookie_path == request_path {
        return true;
    }
    request_path.starts_with(cookie_path)
        && (cookie_path.ends_with('/') || request_path[cookie_path.len()..].starts_with('/'))
}

/// `document.cookie`'s value for the document at `doc_url`: `name=value` pairs joined by `"; "`, the
/// longer paths first and otherwise in the order the jar accepted them (RFC 6265 5.4). It is what a
/// request to `doc_url` carries less every `HttpOnly` cookie. An opaque document reads `""`.
pub fn document_cookie(doc_url: &str) -> String {
    let Ok(uri) = doc_url.parse::<ureq::http::Uri>() else {
        return String::new();
    };
    request_cookies(doc_url, &uri, secure_context(&uri), false)
}

/// Select cookies from the request's jar, using its stored domain and path keys.
pub(super) fn request_cookies(
    url: &str,
    uri: &ureq::http::Uri,
    secure: bool,
    include_http_only: bool,
) -> String {
    let Some((agent, order)) = document_jar(url) else {
        return String::new();
    };
    let Some(host) = host_of(url) else {
        return String::new();
    };
    let request_path = if uri.path().is_empty() {
        "/"
    } else {
        uri.path()
    };
    let mut pairs: Vec<(usize, String)> = Vec::new();
    for ((name, domain, path), raw) in hop_cookie_snapshot(&agent, url, Some(order)) {
        let Ok(parsed) = cookie::Cookie::parse(raw.as_str()) else {
            continue;
        };
        if !include_http_only && parsed.http_only() == Some(true) {
            continue;
        }
        if parsed.secure() == Some(true) && !secure {
            continue;
        }
        // A cookie filed under a parent domain reaches this host only when it named that domain; a
        // host-only cookie belongs to the one host that set it.
        if domain != host && parsed.domain().is_none() {
            continue;
        }
        if !path_matches(&path, request_path) {
            continue;
        }
        pairs.push((path.len(), format!("{name}={}", parsed.value())));
    }
    // A stable sort keeps the jar's acceptance order among cookies of one path length.
    pairs.sort_by_key(|pair| std::cmp::Reverse(pair.0));
    pairs
        .into_iter()
        .map(|(_, pair)| pair)
        .collect::<Vec<_>>()
        .join("; ")
}

/// A `document.cookie = value` write from the document at `doc_url`, filed into the jar that document's
/// requests use as if its server had sent `value` as a `Set-Cookie` header, except that a write naming
/// `HttpOnly`, or one that would replace an `HttpOnly` cookie, is dropped whole: those cookies are the
/// server's. So is a `Secure` one from a document whose own requests could not carry it (an http page
/// that is not loopback), as `Secure` over an insecure channel is refused (RFC 6265bis 5.6). A write
/// that files a cookie asks the debounced writer to save the jar, as the response path does. An opaque
/// document's write, an unparseable one and one over [`MAX_SCRIPT_COOKIE_BYTES`] go nowhere.
pub fn set_document_cookie(doc_url: &str, value: &str) {
    if value.len() > MAX_SCRIPT_COOKIE_BYTES {
        return;
    }
    let Some((agent, order)) = document_jar(doc_url) else {
        return;
    };
    let Ok(parsed) = cookie::Cookie::parse(value) else {
        return;
    };
    if parsed.http_only() == Some(true) || parsed.name().is_empty() {
        return;
    }
    let Ok(uri) = doc_url.parse::<ureq::http::Uri>() else {
        return;
    };
    // RFC 6265bis 5.6 ignores a `Secure` cookie received over an insecure channel. Filed anyway, it
    // would sit in the jar for the host's https requests, which is the fixation the rule stops; so a
    // script's `Secure` write belongs only to a document the jar counts as secure (https, or loopback).
    if parsed.secure() == Some(true) && !secure_context(&uri) {
        return;
    }
    let Ok(header) = ureq::http::HeaderValue::from_str(value) else {
        return;
    };
    let mut headers = ureq::http::HeaderMap::new();
    headers.append(ureq::http::header::SET_COOKIE, header);
    // The cookie this write would replace, as the response path snapshots it before `call()` files the
    // header, so the restore below can put back what the rules say the write may not touch.
    let saved = hop_cookie_snapshot(&agent, doc_url, Some(order));
    {
        let mut jar = agent.cookie_jar_lock();
        if let Some((name, domain, path, _)) = cap_key(value, doc_url) {
            let http_only = jar.get(&domain, &path, &name).is_some_and(|old| {
                cookie::Cookie::parse(old.to_string())
                    .is_ok_and(|old| old.http_only() == Some(true))
            });
            if http_only {
                return;
            }
        }
        // The jar keeps the string it is given, and the saved file needs an absolute `Expires`: a
        // `Max-Age` there would be read back as an age long past on the next run, so the write goes
        // through the same absolute expiry a response's cookie does.
        match ureq::Cookie::parse(cookie_persist::absolute_expiry(value), &uri) {
            Ok(cookie) => {
                // A `Domain=` that does not domain-match this host, or an expired value with nothing
                // to expire, is refused by the jar itself; nothing is filed then.
                if jar.insert(cookie, &uri).is_err() {
                    return;
                }
            }
            Err(_) => return,
        }
    }
    drop_public_suffix_cookies(&agent, &headers, doc_url);
    drop_prefixed_cookies(&agent, &headers, doc_url);
    drop_insecure_none_cookies(&agent, &headers, doc_url);
    restore_clobbered_cookies(&agent, &headers, doc_url, &saved);
    cap_cookies(&agent, &headers, doc_url, Some(order));
    // A filed cookie outlives the run, so the page's own write asks for the debounced save, as a
    // response's cookie does; only the shared jar is the one the file carries.
    if std::ptr::eq(order, &SHARED_COOKIE_ORDER) {
        cookie_persist::cookies_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::path_matches;

    #[test]
    fn a_path_matches_itself_and_the_directories_below_it_only() {
        assert!(path_matches("/", "/a/b"));
        assert!(path_matches("/a", "/a"));
        assert!(path_matches("/a", "/a/b"));
        assert!(path_matches("/a/", "/a/b"));
        assert!(!path_matches("/a", "/ab"));
        assert!(!path_matches("/a/b", "/a"));
    }
}
