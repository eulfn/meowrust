//! `crypto.subtle.digest`: the hash a single-page app's sign-in takes for its PKCE challenge, and
//! that cache keys and integrity checks use. HMAC uses the same hashes in secure contexts. Window-free:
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
fn hmac_matches_rfc_4231_case_1() {
    for (hash, mac) in [
        (
            "SHA-256",
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
        ),
        (
            "SHA-512",
            "87aa7cdea5ef619d4ff0b4241a1d6cb02379f4e2ce4ec2787ad0b30545e17cde\
                     daa833b7d6b8a702038b274eaea3f4e4be9d914eeb61f1702e696c203a126854",
        ),
    ] {
        let got = run(
            "https://example.com/",
            &format!(
                "{HEX}
                 const s = crypto.subtle, data = bytes('Hi There');
                 const raw = new Uint8Array(20).fill(0x0b);
                 const alg = {{name: 'HMAC', hash: '{hash}'}};
                 const key = s.importKey('raw', raw, alg, true, ['sign', 'verify']);
                 raw.fill(0);
                 const tag = Uint8Array.from('{mac}'.match(/../g), x => parseInt(x, 16));
                 const bad = tag.slice();
                 bad[0] ^= 1;
                 out.push(key.then(k => s.sign('HMAC', k, data)).then(b => b instanceof ArrayBuffer && hex(b)));
                 out.push(key.then(k => s.verify('HMAC', k, tag, data)));
                 out.push(key.then(k => s.verify('HMAC', k, bad, data)));
                 out.push(key.then(k => s.exportKey('raw', k)));
                 out.push(s.importKey('raw', raw, alg, false, ['encrypt']));"
            ),
        );
        assert_eq!(
            got,
            [
                mac,
                "true",
                "false",
                "rejected NotSupportedError",
                "rejected SyntaxError"
            ]
        );
    }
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
             out.push(crypto.subtle.sign('ECDSA', null, bytes('abc')));\
             out.push(crypto.subtle.importKey('jwk', {{}}, 'HMAC', false, ['sign']));\
             out.push(crypto.subtle.importKey('raw', bytes('abc'), 'PBKDF2', false, ['deriveBits']));"
        ),
    );
    assert_eq!(
        got,
        [
            "rejected NotSupportedError",
            "rejected TypeError",
            "rejected TypeError",
            "rejected NotSupportedError",
            "rejected NotSupportedError",
            "rejected NotSupportedError"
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
