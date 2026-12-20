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
            // HMAC signs now, but `null` was never imported, so it is not a CryptoKey.
            "rejected TypeError",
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

const FROM_HEX: &str = "var fromHex = (s) => new Uint8Array(s.match(/../g).map((x) => parseInt(x, 16)));\
                        var hmac = (k, h, usages) => crypto.subtle.importKey('raw', fromHex(k),\
                          { name: 'HMAC', hash: h }, false, usages || ['sign', 'verify']);";

/// The everyday case this closes (KNOWN_ISSUES, "crypto.subtle only hashes"): a page checking a JWT's
/// HS256 signature cannot otherwise. RFC 4231's vectors pin the MAC byte for byte, including a key
/// shorter than the output and one longer than the block size (which HMAC hashes first).
#[test]
fn hmac_signs_the_rfc_4231_vectors() {
    let case1_key = "0b".repeat(20);
    let case3_key = "aa".repeat(20);
    let case3_data = "dd".repeat(50);
    let case7_key = "aa".repeat(131);
    let case7_data = "This is a test using a larger than block-size key and a larger than block-size \
                      data. The key needs to be hashed before being used by the HMAC algorithm.";
    let got = run(
        "https://example.com/",
        &format!(
            "{HEX}{FROM_HEX}\
             out.push(hmac('{case1_key}', 'SHA-256')\
               .then((k) => crypto.subtle.sign('HMAC', k, bytes('Hi There'))).then(hex));\
             out.push(hmac('{case1_key}', 'SHA-512')\
               .then((k) => crypto.subtle.sign({{ name: 'hmac' }}, k, bytes('Hi There'))).then(hex));\
             out.push(hmac('4a656665', 'SHA-256')\
               .then((k) => crypto.subtle.sign('HMAC', k, bytes('what do ya want for nothing?'))).then(hex));\
             out.push(hmac('4a656665', 'SHA-512')\
               .then((k) => crypto.subtle.sign('HMAC', k, bytes('what do ya want for nothing?'))).then(hex));\
             out.push(hmac('{case3_key}', 'SHA-256')\
               .then((k) => crypto.subtle.sign('HMAC', k, fromHex('{case3_data}'))).then(hex));\
             out.push(hmac('{case7_key}', 'SHA-256')\
               .then((k) => crypto.subtle.sign('HMAC', k, bytes('{case7_data}'))).then(hex));"
        ),
    );
    assert_eq!(
        got,
        [
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
            "87aa7cdea5ef619d4ff0b4241a1d6cb02379f4e2ce4ec2787ad0b30545e17cdedaa833b7d6b8a702\
             038b274eaea3f4e4be9d914eeb61f1702e696c203a126854",
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
            "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994\
             a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737",
            "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe",
            "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2",
        ]
    );
}

#[test]
fn verify_answers_true_for_the_mac_and_false_for_a_changed_byte_or_message() {
    let got = run(
        "https://example.com/",
        &format!(
            "{HEX}{FROM_HEX}\
             out.push((async () => {{\
               var k = await hmac('4a656665', 'SHA-256');\
               var data = bytes('what do ya want for nothing?');\
               var mac = new Uint8Array(await crypto.subtle.sign('HMAC', k, data));\
               var changed = mac.slice(); changed[0] ^= 1;\
               var short = mac.slice(0, 31);\
               var yes = await crypto.subtle.verify('HMAC', k, mac, data);\
               var flipped = await crypto.subtle.verify('HMAC', k, changed, data);\
               var other = await crypto.subtle.verify('HMAC', k, mac, bytes('what do ya want for nothing!'));\
               var cut = await crypto.subtle.verify('HMAC', k, short, data);\
               return yes + ',' + flipped + ',' + other + ',' + cut;\
             }})().catch((e) => 'rejected ' + e.name));"
        ),
    );
    assert_eq!(got, ["true,false,false,false"]);
}

/// What HMAC did not open: every other algorithm name, every other key format, an exportable key
/// (which still exports nothing, as before), a key whose usages do not hold the operation, and an
/// object that was never imported.
#[test]
fn hmac_refuses_what_it_did_not_open() {
    let got = run(
        "https://example.com/",
        &format!(
            "{HEX}{FROM_HEX}\
             out.push(crypto.subtle.importKey('raw', bytes('k'),\
               {{ name: 'HMAC', hash: 'SHA-256' }}, false, ['encrypt'])\
               .catch((e) => 'rejected ' + e.name));\
             out.push(crypto.subtle.importKey('jwk', {{ k: 'k' }},\
               {{ name: 'HMAC', hash: 'SHA-256' }}, false, ['sign'])\
               .catch((e) => 'rejected ' + e.name));\
             out.push(crypto.subtle.importKey('raw', bytes('k'),\
               {{ name: 'RSA-PSS', hash: 'SHA-256' }}, false, ['sign'])\
               .catch((e) => 'rejected ' + e.name));\
             out.push(crypto.subtle.importKey('raw', bytes('k'),\
               {{ name: 'HMAC', hash: 'MD5' }}, false, ['sign'])\
               .catch((e) => 'rejected ' + e.name));\
             out.push(crypto.subtle.importKey('raw', bytes('k'),\
               {{ name: 'HMAC', hash: 'SHA-256' }}, true, ['sign'])\
               .then((k) => crypto.subtle.exportKey('raw', k))\
               .catch((e) => 'rejected ' + e.name));\
             out.push(hmac('4a656665', 'SHA-256', ['verify'])\
               .then((k) => crypto.subtle.sign('HMAC', k, bytes('x')))\
               .catch((e) => 'rejected ' + e.name));\
             out.push(crypto.subtle.sign('HMAC', {{ type: 'secret' }}, bytes('x'))\
               .catch((e) => 'rejected ' + e.name));\
             out.push(crypto.subtle.sign('RSA-PSS', null, bytes('x'))\
               .catch((e) => 'rejected ' + e.name));\
             out.push(crypto.subtle.verify('HMAC', null, bytes('x'), bytes('y'))\
               .catch((e) => 'rejected ' + e.name));"
        ),
    );
    assert_eq!(
        got,
        [
            "rejected SyntaxError",
            "rejected NotSupportedError",
            "rejected NotSupportedError",
            "rejected NotSupportedError",
            "rejected NotSupportedError",
            "rejected InvalidAccessError",
            "rejected TypeError",
            "rejected NotSupportedError",
            "rejected TypeError",
        ]
    );
}
