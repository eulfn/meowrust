//! `crypto.subtle.digest`: the hash a single-page app's sign-in takes for its PKCE challenge, and
//! that cache keys and integrity checks use. It exists only in a secure context, as in a browser;
//! every other `subtle` method rejects as not supported rather than being undefined. Window-free:
//! `build_page` runs the page's scripts and their promise jobs.

use meow_shell::build_page;

/// Run `body` (which pushes strings, or promises of strings, onto `out`) at `url` and return what it
/// pushed once every promise settled.
fn run(url: &str, body: &str) -> Vec<String> {
    let html = format!(
        "<!doctype html><p id=o></p><script>\
         var out = [];\
         try {{ {body} }} catch (e) {{ out.push('threw ' + e); }}\
         Promise.all(out.map(x => Promise.resolve(x).catch(e => 'rejected ' + e.name)))\
           .then(v => {{ document.getElementById('o').textContent = v.join('|'); }});\
         </script>"
    );
    let doc = build_page(&html, url, None);
    let n = doc.get_element_by_id("o").expect("the output paragraph");
    doc.get_node(n)
        .expect("a node")
        .text_content()
        .split('|')
        .map(str::to_owned)
        .collect()
}

const HEX: &str = "var hex = (b) => Array.from(new Uint8Array(b), x => x.toString(16).padStart(2, '0')).join('');\
                   var bytes = (s) => new TextEncoder().encode(s);";

#[test]
fn digest_hashes_bytes_with_the_sha_family() {
    let got = run(
        "https://example.com/",
        &format!(
            "{HEX}\
             out.push(crypto.subtle.digest('SHA-256', bytes('abc')).then(hex));\
             out.push(crypto.subtle.digest({{ name: 'sha-1' }}, bytes('abc')).then(hex));\
             out.push(crypto.subtle.digest('SHA-384', bytes('abc').buffer).then(hex));\
             out.push(crypto.subtle.digest('SHA-512', new Uint8Array(0)).then(hex));\
             out.push(crypto.subtle.digest('SHA-256', new DataView(bytes('xabcx').buffer, 1, 3)).then(hex));"
        ),
    );
    assert_eq!(
        got,
        [
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "a9993e364706816aba3e25717850c26c9cd0d89d",
            "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7",
            "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        ]
    );
}

#[test]
fn an_unknown_algorithm_or_a_bad_input_rejects() {
    let got = run(
        "https://example.com/",
        &format!(
            "{HEX}\
             out.push(crypto.subtle.digest('MD5', bytes('abc')).then(hex));\
             out.push(crypto.subtle.digest('SHA-256', 'abc').then(hex));\
             out.push(crypto.subtle.sign('HMAC', null, bytes('abc')));\
             out.push(typeof crypto.subtle.importKey);"
        ),
    );
    assert_eq!(
        got,
        [
            "rejected NotSupportedError",
            "rejected TypeError",
            "rejected NotSupportedError",
            "function"
        ]
    );
}

#[test]
fn subtle_exists_only_in_a_secure_context() {
    let insecure = run("http://example.com/", "out.push(typeof crypto.subtle);");
    assert_eq!(insecure, ["undefined"]);
    let local = run("http://localhost/", "out.push(typeof crypto.subtle);");
    assert_eq!(local, ["object"]);
}
