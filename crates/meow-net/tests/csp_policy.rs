//! What a `Content-Security-Policy` allows, read on its own (S13). The end-to-end proof — a page
//! whose scripts are held to the header — is `crates/meow-shell/tests/csp.rs`; these cases pin the
//! parse and the matching rules they rest on.

use meow_net::ScriptPolicy;

const DOC: &str = "https://site.example/dir/page.html";

fn allows(policy: &str, src: &str) -> bool {
    let parsed = ScriptPolicy::parse(policy);
    assert!(parsed.restricts(), "this policy should restrict: {policy}");
    parsed.allows_external(DOC, src)
}

fn inline(policy: &str, nonce: Option<&str>) -> bool {
    ScriptPolicy::parse(policy).allows_inline(nonce)
}

#[test]
fn no_header_and_unjudgeable_directives_restrict_nothing() {
    for policy in [
        "",
        "   ",
        "img-src 'none'",
        "script-src /js/",
        "report-uri /csp",
    ] {
        let parsed = ScriptPolicy::parse(policy);
        assert!(!parsed.restricts(), "{policy:?} should restrict nothing");
        assert!(parsed.allows_inline(None), "{policy:?}: inline");
        assert!(
            parsed.allows_external(DOC, "https://anywhere.test/a.js"),
            "{policy:?}: external"
        );
    }
}

#[test]
fn none_blocks_inline_and_external_alike() {
    assert!(!allows("script-src 'none'", "https://site.example/a.js"));
    assert!(!allows("script-src 'none'", "https://other.test/a.js"));
    assert!(!inline("script-src 'none'", None));
    assert!(!inline("script-src 'none'", Some("abc")));
}

#[test]
fn self_is_the_documents_own_origin() {
    assert!(allows("script-src 'self'", "https://site.example/dir/a.js"));
    assert!(!allows("script-src 'self'", "https://other.test/a.js"));
    // A different port is a different origin, and an http URL on an https document is not "self".
    assert!(!allows(
        "script-src 'self'",
        "https://site.example:8443/a.js"
    ));
    assert!(!allows("script-src 'self'", "http://site.example/a.js"));
    assert!(!inline("script-src 'self'", None));
}

#[test]
fn unsafe_inline_allows_inline_scripts_only() {
    assert!(inline("script-src 'unsafe-inline'", None));
    assert!(!allows(
        "script-src 'unsafe-inline'",
        "https://site.example/a.js"
    ));
}

/// 6079b2b review 1: a nonce is base64 and almost always mixed-case. The parser lowercased the whole
/// token, so the stored nonce never matched the element's attribute and every nonced script on the page
/// was refused. The `'nonce-` prefix itself stays case-insensitive.
#[test]
fn a_nonce_keeps_the_case_it_is_written_in() {
    assert!(inline("script-src 'nonce-AbC+/123'", Some("AbC+/123")));
    assert!(
        !inline("script-src 'nonce-AbC+/123'", Some("abc+/123")),
        "the policy's nonce was lowercased"
    );
    assert!(inline("script-src 'NONCE-AbC'", Some("AbC")));
    assert!(!inline("script-src 'nonce-'", None));
}

#[test]
fn a_nonce_allows_the_inline_script_that_carries_it() {
    assert!(inline("script-src 'nonce-abc123'", Some("abc123")));
    assert!(!inline("script-src 'nonce-abc123'", Some("other")));
    assert!(!inline("script-src 'nonce-abc123'", None));
    // A nonce does not make an external script allowed.
    assert!(!allows(
        "script-src 'nonce-abc123'",
        "https://site.example/a.js"
    ));
}

#[test]
fn hosts_schemes_and_wildcards() {
    assert!(allows(
        "script-src https://cdn.example",
        "https://cdn.example/a.js"
    ));
    assert!(!allows(
        "script-src https://cdn.example",
        "http://cdn.example/a.js"
    ));
    assert!(!allows(
        "script-src https://cdn.example",
        "https://evil.test/a.js"
    ));
    assert!(allows("script-src cdn.example", "https://cdn.example/a.js"));
    assert!(allows("script-src *.example", "https://a.example/a.js"));
    assert!(allows("script-src *.example", "https://example/a.js"));
    assert!(!allows("script-src *.example", "https://notexample/a.js"));
    assert!(allows("script-src https:", "https://anywhere.test/a.js"));
    assert!(!allows("script-src https:", "http://anywhere.test/a.js"));
    assert!(allows("script-src *", "https://anywhere.test/a.js"));
    assert!(!allows("script-src *", "data:text/javascript,alert(1)"));
    assert!(allows("script-src data:", "data:text/javascript,alert(1)"));
}

#[test]
fn every_policy_in_the_header_applies() {
    // A comma separates policies; a script must pass all of them, so a loose second one cannot
    // reopen what the first closed.
    assert!(!allows(
        "script-src 'self', script-src 'none'",
        "https://site.example/a.js"
    ));
    assert!(allows(
        "script-src 'self', img-src 'none'",
        "https://site.example/a.js"
    ));
    // A policy that names no script source at all is not the same as one that names 'none'.
    assert!(allows("default-src *", "https://other.test/a.js"));
    assert!(!allows("default-src 'none'", "https://other.test/a.js"));
    // `script-src` wins over `default-src` whichever order they come in.
    assert!(!allows(
        "script-src 'none'; default-src *",
        "https://site.example/a.js"
    ));
    assert!(!allows(
        "default-src *; script-src 'none'",
        "https://site.example/a.js"
    ));
}

#[test]
fn an_empty_source_list_matches_nothing() {
    // `script-src;` (or `script-src` alone) is a directive with no source: nothing is allowed.
    assert!(!allows("script-src", "https://site.example/a.js"));
    assert!(!inline("script-src", None));
}
