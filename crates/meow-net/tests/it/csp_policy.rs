//! What a `Content-Security-Policy` allows, read on its own (S13). The end-to-end proof — a page
//! whose scripts are held to the header — is `crates/meow-shell/tests/csp.rs`; these cases pin the
//! parse and the matching rules they rest on.

use meow_net::ScriptPolicy;

const DOC: &str = "https://site.example/dir/page.html";

fn allows(policy: &str, src: &str) -> bool {
    allows_nonce(policy, src, None)
}

fn allows_nonce(policy: &str, src: &str, nonce: Option<&str>) -> bool {
    let parsed = ScriptPolicy::parse(policy);
    assert!(parsed.restricts(), "this policy should restrict: {policy}");
    parsed.allows_external(DOC, src, nonce)
}

fn inline(policy: &str, nonce: Option<&str>) -> bool {
    ScriptPolicy::parse(policy).allows_inline(nonce)
}

/// A header that names no directive this build reads restricts nothing: a directive it does not
/// implement (`object-src`, `report-uri`) is absent, not an empty list.
#[test]
fn no_header_and_directives_this_build_does_not_judge_restrict_nothing() {
    for policy in ["", "   ", "object-src 'none'", "report-uri /csp"] {
        let parsed = ScriptPolicy::parse(policy);
        assert!(!parsed.restricts(), "{policy:?} should restrict nothing");
        assert!(parsed.allows_inline(None), "{policy:?}: inline");
        assert!(
            parsed.allows_external(DOC, "https://anywhere.test/a.js", None),
            "{policy:?}: external"
        );
    }
}

/// A directive that is present but whose tokens this build cannot judge is an empty source list, as
/// CSP3 has it: nothing matches, so what it governs is refused — an unknown quoted keyword and a
/// bare path are ignored, not unjudgeable. Only an absent directive says nothing.
#[test]
fn a_directive_with_no_judgeable_source_restricts_everything() {
    for policy in ["script-src 'report-sample'", "script-src /js/"] {
        let parsed = ScriptPolicy::parse(policy);
        assert!(parsed.restricts(), "{policy:?} should restrict");
        assert!(
            !parsed.allows_external(DOC, "https://site.example/a.js", None),
            "{policy:?}: an external script ran"
        );
        assert!(
            !parsed.allows_inline(None),
            "{policy:?}: an inline script ran"
        );
    }
    assert!(
        !ScriptPolicy::parse("img-src 'report-sample'")
            .allows_image(DOC, "https://site.example/i.png"),
        "an unjudgeable img-src admitted an image"
    );
    assert!(
        !ScriptPolicy::parse("style-src /css/")
            .allows_stylesheet(DOC, "https://site.example/s.css"),
        "an unjudgeable style-src admitted a sheet"
    );
    assert!(
        !ScriptPolicy::parse("form-action 'report-sample'")
            .allows_form_action(DOC, "https://site.example/submit"),
        "an unjudgeable form-action admitted a submit"
    );
}

/// A host source that names a path keeps its CSP3 comparison: a trailing `/` is a prefix of the
/// URL's path, and a different path is not a match. Clearing the rest of the list does not change it.
#[test]
fn a_host_path_source_matches_its_prefix() {
    let policy = "script-src https://site.example/js/";
    assert!(allows(policy, "https://site.example/js/a.js"));
    assert!(!allows(policy, "https://site.example/other.js"));
}

/// `img-src` is a directive this build judges now, for images only: it makes the policy restrict,
/// and it says nothing about scripts, so a page whose only directive is `img-src` keeps its scripts.
#[test]
fn img_src_restricts_images_and_not_scripts() {
    let images = ScriptPolicy::parse("img-src 'none'");
    assert!(images.restricts(), "an img-src policy must be carried");
    assert!(!images.allows_image(DOC, "https://site.example/i.png"));
    assert!(images.allows_external(DOC, "https://anywhere.test/a.js", None));
    assert!(images.allows_inline(None));
    assert!(
        ScriptPolicy::parse("frame-src 'none'").allows_image(DOC, "https://site.example/i.png")
    );
}

/// CSP3 lets an insecure expression match the secure upgrade: `http:` matches `https:`, an
/// `http://host` source matches `https://host`, and `'self'` on an http document matches the same
/// host over https on the default ports. The reverse never matches, and a non-default port has to
/// agree with the upgrade.
#[test]
fn an_http_source_matches_the_https_upgrade() {
    let rows: &[(&str, &str, &str, bool)] = &[
        (
            "img-src 'self'",
            "http://a.test/",
            "https://a.test/i.png",
            true,
        ),
        (
            "img-src 'self'",
            "http://a.test/",
            "http://a.test/i.png",
            true,
        ),
        (
            "img-src 'self'",
            "https://a.test/",
            "http://a.test/i.png",
            false,
        ),
        (
            "img-src 'self'",
            "http://a.test/",
            "https://b.test/i.png",
            false,
        ),
        (
            "img-src 'self'",
            "http://a.test:8080/",
            "https://a.test:8080/i.png",
            true,
        ),
        (
            "img-src 'self'",
            "http://a.test:8080/",
            "https://a.test/i.png",
            false,
        ),
        (
            "img-src http:",
            "http://a.test/",
            "https://b.test/i.png",
            true,
        ),
        (
            "img-src http://a.test",
            "http://a.test/",
            "https://a.test/i.png",
            true,
        ),
        (
            "img-src https://a.test",
            "http://a.test/",
            "http://a.test/i.png",
            false,
        ),
    ];
    for (header, document, url, allowed) in rows {
        assert_eq!(
            ScriptPolicy::parse(header).allows_image(document, url),
            *allowed,
            "{header}: {document} -> {url}"
        );
    }
}

/// A fetch list is judged by the sources that can match a URL. An empty list and a list that names
/// only tokens this build cannot judge both name no fetchable source, so every fetch is refused;
/// only an absent directive is no restriction, and a list with one judgeable source is held to it.
/// One row per token kind: `'none'`, empty, modifiers only, unknown only, host, host with a port,
/// a single-label host, an IPv6 literal, a scheme and a mixed list.
#[test]
fn a_fetch_list_that_names_no_matching_source_refuses_every_target() {
    let page = "https://a.test/page";
    let target = "https://a.test/x";
    let rows: &[(&str, &str, &str, bool)] = &[
        // No directive at all: no restriction.
        ("", page, target, true),
        // An empty list.
        ("connect-src", page, target, false),
        // A single source that can never match.
        ("connect-src 'none'", page, target, false),
        // Modifiers only.
        ("connect-src 'unsafe-inline'", page, target, false),
        ("connect-src 'nonce-x'", page, target, false),
        ("connect-src 'strict-dynamic'", page, target, false),
        // A token this build does not know.
        ("connect-src 'report-sample'", page, target, false),
        // A single-label host source names that host, and this target is another one.
        ("connect-src intranet", page, target, false),
        // A host, from both directives.
        ("connect-src https://a.test", page, target, true),
        ("connect-src https://b.test", page, target, false),
        ("connect-src *", page, target, true),
        ("default-src https://a.test", page, target, true),
        ("default-src 'unsafe-inline'", page, target, false),
        // A judgeable source decides the list whatever else it names.
        (
            "connect-src 'unsafe-inline' https://a.test",
            page,
            target,
            true,
        ),
        (
            "connect-src 'unsafe-inline' https://b.test",
            page,
            target,
            false,
        ),
        // A host with a port names that port alone.
        (
            "connect-src https://a.test:8443",
            page,
            "https://a.test:8443/x",
            true,
        ),
        (
            "connect-src https://a.test:8443",
            page,
            "https://a.test:9999/x",
            false,
        ),
        // A single-label host is a host source (CSP3's host grammar), so a page on an intranet
        // server can name it; it was dropped as an unknown token, which refused every fetch.
        (
            "connect-src http://intranet:8080",
            "http://intranet:8080/page",
            "http://intranet:8080/api",
            true,
        ),
        (
            "connect-src http://intranet:8080",
            "http://intranet:8080/page",
            "http://intranet:9090/api",
            false,
        ),
        // CSP3's host-part cannot spell an IPv6 literal: a browser ignores the source, and the
        // fail-closed list then refuses every fetch.
        (
            "connect-src http://[::1]:8080",
            "http://[::1]:8080/page",
            "http://[::1]:8080/x",
            false,
        ),
        // A scheme source names every URL with that scheme, plus the https upgrade from http.
        ("connect-src https:", page, "https://b.test/x", true),
        ("connect-src https:", page, "http://b.test/x", false),
        ("connect-src http:", page, "https://b.test/x", true),
        // A host and a scheme in one list: either source is enough.
        (
            "connect-src https://b.test https:",
            page,
            "https://c.test/x",
            true,
        ),
    ];
    for (header, document, url, allows) in rows {
        assert_eq!(
            ScriptPolicy::parse(header).allows_connect(document, url),
            *allows,
            "{header:?} for {url}"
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
    // CSP3 6.7.2.10: the `*.` form prepends a dot to the remainder, so the bare host is not a
    // wildcard match (the old assertion here pinned the fail-open).
    assert!(!allows("script-src *.example", "https://example/a.js"));
    assert!(!allows("script-src *.example", "https://notexample/a.js"));
    assert!(allows("script-src https:", "https://anywhere.test/a.js"));
    assert!(!allows("script-src https:", "http://anywhere.test/a.js"));
    assert!(allows("script-src *", "https://anywhere.test/a.js"));
    assert!(!allows("script-src *", "data:text/javascript,alert(1)"));
    assert!(allows("script-src data:", "data:text/javascript,alert(1)"));
}

/// A token the host grammar rejects must still keep its list a restriction. The previous parser took
/// any host with a dot (or `localhost`) whatever its characters, so `script-src
/// https://my_cdn.example.com` blocked every script; a token that parses to `None` instead makes a
/// list of such tokens unjudgeable, which is fail-open for script, style, img and form — every script
/// from any origin runs. Chrome ignores the invalid source and treats the empty rest as `'none'`, so
/// it blocks.
#[test]
fn a_rejected_host_still_restricts_the_list() {
    for policy in [
        "script-src https://my_cdn.example.com",
        "script-src \"https://cdn.example.com\"",
        "default-src example.com.",
    ] {
        assert!(
            !allows(policy, "https://evil.test/x.js"),
            "{policy}: a script from another origin ran"
        );
        assert!(!inline(policy, None), "{policy}: an inline script ran");
    }
    // The same `default-src` fallback carries the malformed host to styles and images.
    let fallback = ScriptPolicy::parse("default-src example.com.");
    assert!(!fallback.allows_stylesheet(DOC, "https://b.test/a.css"));
    assert!(!fallback.allows_image(DOC, "https://b.test/i.png"));
    let images = ScriptPolicy::parse("img-src example.com.");
    assert!(!images.allows_image(DOC, "https://b.test/i.png"));
}

#[test]
fn a_wildcard_host_source_matches_subdomains_only() {
    // CSP3 6.7.2.10: `*.example.com` becomes the suffix `.example.com`, so the apex is not a match.
    assert!(
        !allows("script-src *.example.com", "https://example.com/x.js"),
        "the wildcard source admitted the bare host"
    );
    assert!(allows(
        "script-src *.example.com",
        "https://a.example.com/x.js"
    ));
    assert!(allows(
        "script-src *.example.com",
        "https://a.b.example.com/x.js"
    ));
    // A non-wildcard host source still names exactly that host.
    assert!(allows("script-src example.com", "https://example.com/x.js"));
    assert!(
        !allows("script-src example.com", "https://a.example.com/x.js"),
        "a bare host source matched a subdomain"
    );
}

/// A host-part of exactly `*` names every host under the source's scheme: `https://*` is an image
/// source for any https host, and the scheme still decides (no plain-http image under `https://*`).
#[test]
fn a_bare_star_host_matches_any_host_under_its_scheme() {
    let images = ScriptPolicy::parse("img-src https://*");
    assert!(
        images.allows_image(DOC, "https://a.example/i.png"),
        "https://* refused an https image on another host"
    );
    assert!(
        !images.allows_image(DOC, "http://a.example/i.png"),
        "https://* admitted a plain-http image"
    );
    let any_http = ScriptPolicy::parse("img-src http://*");
    assert!(any_http.allows_image(DOC, "http://a.example/i.png"));
    // The http source keeps CSP3's secure upgrade, as `http:` does.
    assert!(any_http.allows_image(DOC, "https://a.example/i.png"));
}

/// CSP3's scheme grammar is ALPHA *(ALPHA / DIGIT / "+" / "-" / "."), so a scheme source may carry
/// `-`, `+`, `.` and digits after its first letter; `chrome-extension:` is a scheme, not a host.
#[test]
fn a_scheme_source_follows_the_csp_scheme_grammar() {
    let styles = ScriptPolicy::parse("style-src chrome-extension:");
    assert!(
        styles.allows_stylesheet(DOC, "chrome-extension://abc/x.css"),
        "chrome-extension: was misread as a host source"
    );
    assert!(
        !styles.allows_stylesheet(DOC, "https://abc/x.css"),
        "chrome-extension: admitted an https stylesheet"
    );
    // A leading digit is not a scheme: CSP3's scheme grammar starts with ALPHA, so `1chrome:` is
    // not a source at all. It leaves the directive named but empty — equal to the same directive
    // with no source — rather than a `1chrome:` scheme source no URL could ever name.
    let digit = ScriptPolicy::parse("style-src 1chrome:");
    assert_eq!(
        digit,
        ScriptPolicy::parse("style-src"),
        "1chrome: was kept as a source"
    );
    assert!(!digit.allows_stylesheet(DOC, "https://abc/x.css"));
}

/// Only one `*.` prefix is a wildcard: `*.*.example.com` is not a source for `example.com`, and
/// `*.*` must not strip down to a bare `*` host that admits every host. Each malformed host token
/// admits no http or https URL.
#[test]
fn a_double_star_host_source_admits_nothing() {
    for policy in [
        "img-src *.*",
        "img-src https://*.*",
        "img-src *.*:443",
        "img-src *.*.example.com",
        "img-src *.",
        "img-src **",
        "img-src https://*.",
    ] {
        let images = ScriptPolicy::parse(policy);
        for url in [
            "https://a.example/i.png",
            "https://a.example.com/i.png",
            "https://example.com/i.png",
            "https://a.b.example.com/i.png",
            "https://site.example/i.png",
            "http://a.example/i.png",
        ] {
            assert!(!images.allows_image(DOC, url), "{policy} admitted {url}");
        }
    }
}

/// A host source keeps its port: `https://cdn.example:8443` names one origin, not the whole host.
#[test]
fn a_host_source_port_must_match_the_url() {
    assert!(allows(
        "script-src https://cdn.example:8443",
        "https://cdn.example:8443/a.js"
    ));
    assert!(
        !allows(
            "script-src https://cdn.example:8443",
            "https://cdn.example:9999/a.js"
        ),
        "the policy's port was ignored"
    );
    // A port the URL does not write is the scheme's default, so a source naming 8443 leaks nowhere.
    assert!(!allows(
        "script-src https://cdn.example:8443",
        "https://cdn.example/a.js"
    ));
    // `:443` is the default for https, so it names the same origin as no port at all.
    assert!(allows(
        "script-src https://cdn.example:443",
        "https://cdn.example/a.js"
    ));
    assert!(allows(
        "script-src https://cdn.example:443",
        "https://cdn.example:443/a.js"
    ));
    // A source that names no port still allows any port.
    assert!(allows(
        "script-src https://cdn.example",
        "https://cdn.example:9999/a.js"
    ));
}

/// A host source keeps its path: a trailing `/` makes it a prefix, anything else must match exactly.
#[test]
fn a_host_source_path_must_match_the_url() {
    assert!(allows(
        "script-src https://cdn.example/lib/",
        "https://cdn.example/lib/a.js"
    ));
    assert!(
        !allows(
            "script-src https://cdn.example/lib/",
            "https://cdn.example/other/x.js"
        ),
        "the policy's path was ignored"
    );
    // Without the trailing `/` the path is exact: it names no children.
    assert!(!allows(
        "script-src https://cdn.example/lib",
        "https://cdn.example/lib/a.js"
    ));
    assert!(allows(
        "script-src https://cdn.example/lib",
        "https://cdn.example/lib"
    ));
    // `https://cdn.example/` is the root prefix: every path on the host.
    assert!(allows(
        "script-src https://cdn.example/",
        "https://cdn.example/other/x.js"
    ));
    // A source that names no path still allows any path.
    assert!(allows(
        "script-src https://cdn.example",
        "https://cdn.example/other/x.js"
    ));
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

/// CSP3: a directive that appears more than once uses the first occurrence. A policy that closed
/// scripts with `script-src 'none'` used to be reopened by a later `script-src *`.
#[test]
fn a_repeated_directive_keeps_the_first_one() {
    assert!(
        !allows(
            "script-src 'none'; script-src *",
            "https://anywhere.test/a.js"
        ),
        "a second script-src reopened the first"
    );
    assert!(
        !inline("script-src 'none'; script-src 'unsafe-inline'", None),
        "a second script-src reopened inline scripts"
    );
    assert!(!allows(
        "default-src 'none'; default-src *",
        "https://anywhere.test/a.js"
    ));
    // The first script-src still wins over default-src, wherever the duplicate sits.
    assert!(!allows(
        "script-src 'none'; default-src *; script-src *",
        "https://anywhere.test/a.js"
    ));
}

/// CSP3 ignores `'unsafe-inline'` when a nonce or hash source is listed. The common strict policy
/// `'nonce-R' 'unsafe-inline' 'strict-dynamic' https:` therefore must not run a plain inline script.
#[test]
fn unsafe_inline_is_ignored_when_a_nonce_is_listed() {
    let strict = "script-src 'nonce-R' 'unsafe-inline' 'strict-dynamic' https:";
    assert!(
        !inline(strict, None),
        "an inline script without the nonce ran"
    );
    assert!(!inline(strict, Some("other")), "a wrong nonce ran inline");
    // A bare nonce suppresses unsafe-inline too.
    assert!(!inline("script-src 'nonce-R' 'unsafe-inline'", None));
    // A hash source suppresses it as well.
    assert!(!inline(
        "script-src 'sha256-abc' 'unsafe-inline' https:",
        None
    ));
}

/// CSP3 with `'strict-dynamic'` ignores host, scheme, `'self'` and `'unsafe-inline'`, so a policy
/// naming `https:` no longer admits any https script.
#[test]
fn strict_dynamic_ignores_hosts_schemes_and_self() {
    let strict = "script-src 'nonce-R' 'unsafe-inline' 'strict-dynamic' https:";
    assert!(
        !allows(strict, "https://anywhere.test/a.js"),
        "https: still admitted an https script under strict-dynamic"
    );
    assert!(!allows(
        "script-src 'self' 'strict-dynamic' 'nonce-R'",
        "https://site.example/a.js"
    ));
    assert!(!allows(
        "script-src https://cdn.example 'strict-dynamic' 'nonce-R'",
        "https://cdn.example/a.js"
    ));
    // The nonce is the one thing strict-dynamic still honours.
    assert!(
        allows_nonce(strict, "https://anywhere.test/a.js", Some("R")),
        "the nonce did not admit the external script"
    );
}

/// An external script that carries the nonce the policy names runs even when no host source matches:
/// the nonce is the authorisation (CSP3). `allows_external` took no nonce, so `script-src 'nonce-R'`
/// refused every nonced `<script src>`.
#[test]
fn a_nonce_authorises_an_external_script() {
    assert!(allows_nonce(
        "script-src 'nonce-R'",
        "https://site.example/a.js",
        Some("R")
    ));
    assert!(!allows_nonce(
        "script-src 'nonce-R'",
        "https://site.example/a.js",
        Some("other")
    ));
    assert!(!allows_nonce(
        "script-src 'nonce-R'",
        "https://site.example/a.js",
        None
    ));
}

/// CSP3: a hash source allows exactly the inline script whose bytes it digests, and its presence
/// suppresses `'unsafe-inline'`; a value that is not valid base64 is that one source ignored, not the
/// whole policy. Before this, hashes were only remembered and every inline script ran under a
/// hash-only policy.
#[test]
fn a_hash_source_allows_only_the_script_it_names() {
    // sha256("allowed()"), so the test does not need a digest implementation of its own.
    let good = "RVNSRICCANwKsev8KpGpQz8EI8kp0PQdKu4JhdPu90c=";
    let hashed = format!("script-src 'sha256-{good}'");
    let parsed = ScriptPolicy::parse(&hashed);
    assert!(parsed.restricts(), "a hash-only policy must restrict");
    assert!(parsed.allows_inline_script("allowed()", None));
    assert!(!parsed.allows_inline_script("denied()", None));
    assert!(!parsed.allows_inline_script("", None));
    assert!(
        !parsed.allows_inline(None),
        "a hash source must suppress 'unsafe-inline'"
    );
    assert!(
        !parsed.allows_external(DOC, "https://site.example/a.js", None),
        "a hash-only policy must not allow external scripts"
    );

    // A wrong digest (same length) and the wrong algorithm both refuse.
    assert!(
        !ScriptPolicy::parse(&format!("script-src 'sha256-{}'", "A".repeat(good.len())))
            .allows_inline_script("allowed()", None)
    );

    // A malformed value is one ignored source, so the valid one beside it still matches.
    let mixed = format!("script-src 'sha256-{good}' 'sha256-not*base64'");
    assert!(ScriptPolicy::parse(&mixed).allows_inline_script("allowed()", None));
    assert!(!ScriptPolicy::parse(&mixed).allows_inline_script("denied()", None));

    // 'unsafe-inline' is still ignored when a hash is listed beside it.
    let loose = format!("script-src 'sha256-{good}' 'unsafe-inline'");
    assert!(ScriptPolicy::parse(&loose).allows_inline_script("allowed()", None));
    assert!(!ScriptPolicy::parse(&loose).allows_inline_script("denied()", None));

    // A nonce still authorises any inline text.
    let nonced = ScriptPolicy::parse("script-src 'nonce-R'");
    assert!(nonced.allows_inline_script("anything", Some("R")));
    assert!(!nonced.allows_inline_script("anything", Some("other")));
}

/// CSP3: `'strict-dynamic'` admits the scripts a page's own trusted script adds, whatever their URL —
/// only a parser-inserted one without the nonce is refused, which `allows_external` still does.
#[test]
fn strict_dynamic_admits_a_script_the_page_itself_added() {
    let strict =
        ScriptPolicy::parse("script-src 'nonce-R' 'unsafe-inline' 'strict-dynamic' https:");
    assert!(
        strict.allows_added_external(DOC, "https://cdn.example/x.js", None),
        "strict-dynamic refused a script the page's own script added"
    );
    // Without strict-dynamic the added-script rule is the parser rule exactly.
    let nonce_only = ScriptPolicy::parse("script-src 'nonce-R'");
    assert!(!nonce_only.allows_added_external(DOC, "https://cdn.example/x.js", None));
    let host = ScriptPolicy::parse("script-src https://cdn.example");
    assert!(host.allows_added_external(DOC, "https://cdn.example/x.js", None));
}

/// CSP3: a nonce or hash source makes `'unsafe-inline'` inert for styles too, so a policy that pins
/// its styles with a hash does not fall open to every inline style. This build cannot match a style's
/// text to its hash, so only a nonced `<style>` still runs then.
#[test]
fn a_style_hash_or_nonce_makes_unsafe_inline_inert() {
    let style =
        |policy: &str, nonce: Option<&str>| ScriptPolicy::parse(policy).allows_inline_style(nonce);
    assert!(
        style("style-src 'unsafe-inline'", None),
        "'unsafe-inline' alone was refused"
    );
    assert!(
        !style("style-src 'sha256-AAAA' 'unsafe-inline'", None),
        "a style hash did not suppress 'unsafe-inline'"
    );
    assert!(
        !style("style-src 'sha256-AAAA'", None),
        "a hash-only style list allowed every inline style"
    );
    assert!(
        !style("style-src 'nonce-R' 'unsafe-inline'", None),
        "a style nonce did not suppress 'unsafe-inline'"
    );
    assert!(
        style("style-src 'nonce-R' 'unsafe-inline'", Some("R")),
        "a matching nonce must still run its style"
    );
}

/// CSP3 splits the style directive the way it splits scripts: `style-src-elem` governs `<style>`
/// blocks and linked stylesheets, `style-src-attr` governs `style=` attributes, and each falls back
/// to `style-src` and then `default-src` only when it is absent.
#[test]
fn style_src_attr_overrides_style_src_for_style_attributes() {
    let split = "style-src 'unsafe-inline'; style-src-attr 'none'";
    assert!(
        ScriptPolicy::parse(split).allows_inline_style(None),
        "{split}: the style block follows the element list"
    );
    assert!(
        !ScriptPolicy::parse(split).allows_style_attribute(),
        "{split}: the style attribute follows the attribute list"
    );
}

#[test]
fn style_src_elem_overrides_style_src_for_style_blocks() {
    let split = "style-src-elem 'none'; style-src 'unsafe-inline'";
    assert!(
        !ScriptPolicy::parse(split).allows_inline_style(None),
        "{split}: the style block follows the element list"
    );
    assert!(
        ScriptPolicy::parse(split).allows_style_attribute(),
        "{split}: the style attribute follows the attribute list"
    );
    assert!(
        !ScriptPolicy::parse(split).allows_stylesheet(DOC, "https://site.example/s.css"),
        "{split}: a linked stylesheet follows the element list"
    );
    let elem_self = "style-src-elem 'self'; style-src 'none'";
    assert!(
        ScriptPolicy::parse(elem_self).allows_stylesheet(DOC, "https://site.example/s.css"),
        "{elem_self}: a linked stylesheet follows the element list"
    );
}

#[test]
fn style_src_elem_nonce_does_not_authorise_a_style_attribute() {
    let nonce_only = ScriptPolicy::parse("style-src-elem 'nonce-abc'");
    assert!(nonce_only.allows_inline_style(Some("abc")));
    assert!(!nonce_only.allows_inline_style(None));
    assert!(
        nonce_only.allows_style_attribute(),
        "no attribute list names the attribute"
    );
    let named = "style-src-elem 'nonce-abc'; style-src-attr 'nonce-abc'";
    assert!(
        !ScriptPolicy::parse(named).allows_style_attribute(),
        "{named}: a nonce never authorises a style attribute"
    );
    let fallback = "style-src 'nonce-abc'";
    assert!(
        !ScriptPolicy::parse(fallback).allows_style_attribute(),
        "{fallback}: the fallback attribute list names a nonce, which authorises no attribute"
    );
    let hashed = "style-src-attr 'sha256-AAAA' 'unsafe-inline'";
    assert!(
        !ScriptPolicy::parse(hashed).allows_style_attribute(),
        "{hashed}: a hash suppresses 'unsafe-inline' and authorises no attribute"
    );
    assert!(
        ScriptPolicy::parse("style-src-attr 'unsafe-inline'").allows_style_attribute(),
        "'unsafe-inline' allows a style attribute"
    );
}

#[test]
fn style_src_attr_alone_refuses_only_attributes() {
    let only_attr = ScriptPolicy::parse("style-src-attr 'none'");
    assert!(
        only_attr.restricts(),
        "a header naming only style-src-attr is a policy"
    );
    assert!(!only_attr.allows_style_attribute());
    assert!(
        only_attr.allows_inline_style(None),
        "with no element list the style block is unrestricted"
    );
    assert!(
        only_attr.allows_stylesheet(DOC, "https://site.example/s.css"),
        "with no element list a linked stylesheet is unrestricted"
    );
    assert!(
        ScriptPolicy::parse("default-src 'unsafe-inline'").allows_style_attribute(),
        "the attribute list falls back to default-src"
    );
    assert!(
        !ScriptPolicy::parse("default-src 'none'").allows_style_attribute(),
        "the attribute list falls back to default-src 'none'"
    );
    let unjudgeable = ScriptPolicy::parse("style-src-attr 'report-sample'");
    assert!(
        unjudgeable.restricts(),
        "an unjudgeable style-src-attr is still a policy"
    );
    assert!(
        !unjudgeable.allows_style_attribute(),
        "an unjudgeable attribute list refuses every attribute"
    );
}

fn handler(policy: &str) -> bool {
    ScriptPolicy::parse(policy).allows_inline_handler()
}

#[test]
fn strict_dynamic_makes_unsafe_inline_inert_for_handlers() {
    assert!(!handler(
        "script-src 'strict-dynamic' 'unsafe-inline' https:"
    ));
    assert!(!handler("script-src-attr 'strict-dynamic' 'unsafe-inline'"));
    assert!(!handler("default-src 'strict-dynamic' 'unsafe-inline'"));
    assert!(
        handler("script-src 'unsafe-inline' https:"),
        "control: no strict-dynamic still allows"
    );
}

/// CSP3 splits the script directive three ways: `script-src-elem` is what a `<script>` element is
/// judged by, `script-src-attr` what an inline `on…=` handler is judged by, and each falls back to
/// `script-src` and then to `default-src` when it is absent.
#[test]
fn script_src_elem_and_attr_override_script_src_for_their_own_kind() {
    let elem = "script-src 'self'; script-src-elem http://127.0.0.1:1";
    assert!(allows(elem, "http://127.0.0.1:1/a.js"), "{elem}");
    assert!(
        !allows(elem, "https://site.example/a.js"),
        "{elem}: the element list overrides 'self'"
    );
    assert!(
        ScriptPolicy::parse("script-src 'none'; script-src-elem 'unsafe-inline'")
            .allows_inline_script("x", None),
        "an inline <script> follows the element list"
    );

    // A handler follows the attribute list, and only it: the element list still runs the <script>.
    let split = "script-src 'unsafe-inline'; script-src-attr 'none'";
    assert!(!handler(split), "{split}: the handler");
    assert!(
        ScriptPolicy::parse(split).allows_inline_script("x", None),
        "{split}: the inline <script> is the element list's"
    );
    assert!(
        ScriptPolicy::parse(split).allows_inline(None),
        "{split}: allows_inline reads the element list, not the handler's"
    );
    assert!(
        handler("script-src 'none'; script-src-attr 'unsafe-inline'"),
        "the attribute list can allow what the element list refuses"
    );
}

/// Each variant falls back to `script-src` and then `default-src`, and a header naming only a variant
/// is a policy rather than nothing.
#[test]
fn each_variant_falls_back_to_script_src_and_default_src() {
    assert!(allows(
        "script-src http://127.0.0.1:1",
        "http://127.0.0.1:1/a.js"
    ));
    assert!(
        handler("script-src 'unsafe-inline'"),
        "the handler falls back to script-src"
    );
    assert!(!handler("script-src 'none'"), "and to its refusal");
    assert!(allows(
        "default-src http://127.0.0.1:1",
        "http://127.0.0.1:1/a.js"
    ));
    assert!(
        handler("default-src 'unsafe-inline'"),
        "the handler falls back to default-src"
    );

    let only_attr = ScriptPolicy::parse("script-src-attr 'none'");
    assert!(
        only_attr.restricts(),
        "a header naming only script-src-attr is a policy"
    );
    assert!(
        !only_attr.allows_inline_handler(),
        "and its 'none' refuses handlers"
    );
    let only_elem = ScriptPolicy::parse("script-src-elem 'none'");
    assert!(
        only_elem.restricts(),
        "a header naming only script-src-elem is a policy"
    );
    assert!(
        !only_elem.allows_external(DOC, "https://site.example/a.js", None),
        "and its 'none' refuses element scripts"
    );
}

/// A `script-src-attr` whose only tokens this build cannot judge is present with an empty source
/// list: it refuses every handler rather than falling back to `script-src`. The fallback applies
/// only when the directive is absent.
#[test]
fn an_unjudgeable_attr_list_refuses_handlers() {
    let strict = ScriptPolicy::parse("script-src 'none'; script-src-attr 'report-sample'");
    assert!(
        !strict.allows_inline_handler(),
        "the element list's 'none' holds"
    );
    assert!(!strict.allows_inline_script("alert(1)", None));
    assert!(
        !handler("script-src-attr 'report-sample'"),
        "an unjudgeable attribute list restricts every handler"
    );
    assert!(
        !handler("script-src-attr /js/"),
        "a path token is ignored, leaving the list empty"
    );
    assert!(
        handler("script-src 'none'; script-src-attr 'unsafe-inline'"),
        "a judgeable attribute list still decides on its own"
    );
    // With no `script-src-attr` at all, the fallback list still governs handlers.
    assert!(handler("script-src 'unsafe-inline'"));
    assert!(!handler("script-src 'none'"));
}

/// `font-src` holds the fonts a page's stylesheets name, falling back to `default-src`: `'none'` in
/// either refuses every font, a listed host admits only its own, and a policy that names only
/// `font-src` is carried — it restricts, and it still says nothing about scripts or images.
#[test]
fn font_src_restricts_fonts_and_only_fonts() {
    for policy in ["font-src 'none'", "default-src 'none'"] {
        let parsed = ScriptPolicy::parse(policy);
        assert!(parsed.restricts(), "{policy} was dropped");
        assert!(
            !parsed.allows_font(DOC, "https://site.example/f.woff2"),
            "{policy} admitted a font"
        );
    }
    let listed = ScriptPolicy::parse("font-src https://fonts.example/");
    assert!(
        listed.allows_font(DOC, "https://fonts.example/f.woff2"),
        "a listed host was refused"
    );
    assert!(
        !listed.allows_font(DOC, "https://other.example/f.woff2"),
        "another host was admitted"
    );
    assert!(
        listed.allows_external(DOC, "https://anywhere.test/a.js", None),
        "a font-src-only policy restricted a script"
    );
    assert!(
        listed.allows_image(DOC, "https://anywhere.test/i.png"),
        "a font-src-only policy restricted an image"
    );
    assert!(
        ScriptPolicy::parse("font-src 'self'").allows_font(DOC, "https://site.example/f.woff2"),
        "'self' refused the document's own font"
    );
    assert!(
        !ScriptPolicy::parse("font-src 'report-sample'")
            .allows_font(DOC, "https://site.example/f.woff2"),
        "an unjudgeable font-src admitted a font"
    );
    assert!(
        ScriptPolicy::parse("").allows_font(DOC, "https://anywhere.test/f.woff2"),
        "a page with no header refused its font"
    );
}

/// `worker-src` holds the script a worker starts from, falling back to `child-src` and then
/// `default-src`: `worker-src` wins when it is named, a `worker-src`-only policy is carried, and a
/// list left with no judgeable source refuses every worker.
#[test]
fn worker_src_restricts_workers_through_its_fallbacks() {
    for policy in [
        "worker-src 'none'",
        "child-src 'none'",
        "default-src 'none'",
    ] {
        let parsed = ScriptPolicy::parse(policy);
        assert!(parsed.restricts(), "{policy} was dropped");
        assert!(
            !parsed.allows_worker(DOC, "https://site.example/w.js"),
            "{policy} admitted a worker"
        );
    }
    let named = ScriptPolicy::parse("worker-src 'self'; child-src 'none'");
    assert!(
        named.allows_worker(DOC, "https://site.example/w.js"),
        "worker-src did not win over child-src"
    );
    assert!(
        !named.allows_worker(DOC, "https://other.test/w.js"),
        "another origin's worker was admitted"
    );
    let only = ScriptPolicy::parse("worker-src 'none'");
    assert!(
        only.allows_external(DOC, "https://site.example/a.js", None),
        "a worker-src-only policy restricted a script"
    );
    assert!(
        !ScriptPolicy::parse("worker-src /w/").allows_worker(DOC, "https://site.example/w.js"),
        "an unjudgeable worker-src admitted a worker"
    );
    assert!(
        ScriptPolicy::parse("").allows_worker(DOC, "https://site.example/w.js"),
        "a page with no header refused its worker"
    );
}

/// `frame-src` holds the document an `<iframe>` names, falling back to `child-src` and then
/// `default-src`: `frame-src` wins when it is named, a `frame-src`-only policy is carried, and a
/// list left with no judgeable source refuses every frame.
#[test]
fn frame_src_restricts_frames_through_its_fallbacks() {
    for policy in ["frame-src 'none'", "child-src 'none'", "default-src 'none'"] {
        let parsed = ScriptPolicy::parse(policy);
        assert!(parsed.restricts(), "{policy} was dropped");
        assert!(
            !parsed.allows_frame(DOC, "https://site.example/frame.html"),
            "{policy} admitted a frame"
        );
    }
    let named = ScriptPolicy::parse("frame-src 'self'; child-src 'none'");
    assert!(
        named.allows_frame(DOC, "https://site.example/frame.html"),
        "frame-src did not win over child-src"
    );
    assert!(
        !named.allows_frame(DOC, "https://other.test/frame.html"),
        "another origin's frame was admitted"
    );
    let only = ScriptPolicy::parse("frame-src 'none'");
    assert!(
        only.allows_external(DOC, "https://site.example/a.js", None),
        "a frame-src-only policy restricted a script"
    );
    assert!(
        !ScriptPolicy::parse("frame-src /f/").allows_frame(DOC, "https://site.example/frame.html"),
        "an unjudgeable frame-src admitted a frame"
    );
    assert!(
        !ScriptPolicy::parse("frame-src").allows_frame(DOC, "https://site.example/frame.html"),
        "an empty frame-src admitted a frame"
    );
    assert!(
        ScriptPolicy::parse("").allows_frame(DOC, "https://site.example/frame.html"),
        "a page with no header refused its frame"
    );
}
