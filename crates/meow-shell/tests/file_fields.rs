//! File inputs in a submitted form. A browser sends a named `<input type=file>` even when nothing
//! was chosen: in multipart as a part with `filename=""` and an empty `application/octet-stream`
//! body, in the other encodings as `name=` with an empty value. Servers that expect the field (a
//! profile form with an optional avatar) reject a body that leaves it out.

use std::sync::Arc;
use std::time::{Duration, Instant};

use blitz_dom::Document;
use blitz_traits::net::{Entry, EntryValue, FormData};
use blitz_traits::time::Timestamp;
use meow_shell::build_page;
use meow_shell::interact::{LinkNav, encode_form};

/// The POST a page's own scripted submit queues: `(content type, body)`.
fn queued_post(page: &str) -> (String, Vec<u8>) {
    let mut doc = build_page(page, "http://example.test/form", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    assert!(
        doc.tick(Instant::now() + Duration::from_secs(1)),
        "the script did not run"
    );
    let request = links
        .take_last_for(doc.id())
        .expect("the submit queued no navigation");
    request.post.expect("a submit is a POST")
}

fn page(enctype: &str, fields: &str) -> String {
    format!(
        "<!doctype html><title>Upload</title><body>\
         <form id=f action=\"http://example.test/send\" method=\"post\" enctype=\"{enctype}\">\
         {fields}</form><script>\
         setTimeout(function () {{ document.getElementById('f').requestSubmit(); }}, 0);\
         </script></body>"
    )
}

/// A multipart form with a file input sends its part, in tree order, between the text fields.
#[test]
fn a_multipart_form_sends_an_empty_file_part_for_a_file_input() {
    let (content_type, body) = queued_post(&page(
        "multipart/form-data",
        "<input name=\"user\" value=\"alice\"><input type=\"file\" name=\"avatar\">\
         <input name=\"note\" value=\"hi\">",
    ));
    let boundary = content_type
        .strip_prefix("multipart/form-data; boundary=")
        .unwrap_or_else(|| panic!("no boundary in {content_type}"));
    assert_eq!(
        String::from_utf8(body).unwrap(),
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"user\"\r\n\r\nalice\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"avatar\"; filename=\"\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"note\"\r\n\r\nhi\r\n\
             --{boundary}--\r\n"
        )
    );
}

/// The urlencoded default and `text/plain` carry a file input as its name with an empty value; a
/// disabled or unnamed file input sends nothing, as any other control.
#[test]
fn other_encodings_send_a_file_input_as_an_empty_value() {
    let fields = "<input name=\"user\" value=\"alice\"><input type=\"file\" name=\"avatar\">\
                  <input type=\"file\" name=\"off\" disabled><input type=\"file\">";
    let (_, body) = queued_post(&page("application/x-www-form-urlencoded", fields));
    assert_eq!(String::from_utf8(body).unwrap(), "user=alice&avatar=");
    let (_, body) = queued_post(&page("text/plain", fields));
    assert_eq!(
        String::from_utf8(body).unwrap(),
        "user=alice\r\navatar=\r\n"
    );
}

/// A chosen file that grew past the cap after the pick is not read whole into the body: the read
/// stops at the cap, so a path swapped for an endless device cannot grow the body without limit.
#[test]
fn a_file_that_grew_past_the_cap_is_not_read_whole() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("file_fields");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("huge.bin");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(meow_shell::file_picker::MAX_CHOSEN_BYTES + 1)
        .unwrap();
    drop(file);
    let data = FormData(vec![Entry {
        name: "avatar".into(),
        value: EntryValue::File(path.clone()),
    }]);
    let (content_type, body) = encode_form("multipart/form-data", &data);
    let boundary = content_type
        .strip_prefix("multipart/form-data; boundary=")
        .unwrap_or_else(|| panic!("no boundary in {content_type}"));
    assert_eq!(
        String::from_utf8(body).unwrap(),
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"avatar\"; filename=\"huge.bin\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n\r\n\
             --{boundary}--\r\n"
        )
    );
    std::fs::remove_file(&path).unwrap();
}

/// Two chosen files that each fit the per-file cap but together pass it do not both go into one
/// body: the page picks at most `MAX_CHOSEN_FILES` files, so a body bounded only per file would grow
/// to 64 × the cap.
#[test]
fn files_over_the_cap_together_send_the_second_empty() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("file_fields");
    std::fs::create_dir_all(&dir).unwrap();
    let each = 40u64 << 20;
    assert!(each < meow_shell::file_picker::MAX_CHOSEN_BYTES);
    assert!(each * 2 > meow_shell::file_picker::MAX_CHOSEN_BYTES);
    let mut paths = Vec::new();
    for name in ["first.bin", "second.bin"] {
        let path = dir.join(name);
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(each).unwrap();
        drop(file);
        paths.push(path);
    }
    let data = FormData(
        paths
            .iter()
            .map(|path| Entry {
                name: "avatar".into(),
                value: EntryValue::File(path.clone()),
            })
            .collect(),
    );

    let (content_type, body) = encode_form("multipart/form-data", &data);
    let boundary = content_type
        .strip_prefix("multipart/form-data; boundary=")
        .unwrap_or_else(|| panic!("no boundary in {content_type}"));
    let mut expected = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"avatar\"; filename=\"first.bin\"\r\n\
         Content-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    expected.resize(expected.len() + each as usize, 0);
    expected.extend_from_slice(
        format!(
            "\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"avatar\"; \
             filename=\"second.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n\r\n\
             --{boundary}--\r\n"
        )
        .as_bytes(),
    );
    assert_eq!(body, expected);
    for path in &paths {
        std::fs::remove_file(path).unwrap();
    }
}

/// A script cannot drop a chosen file by writing a non-empty value: the write throws
/// InvalidStateError and the form still sends the file the user chose.
#[test]
fn a_script_write_to_a_chosen_file_input_keeps_the_file() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("file_fields");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("keep.txt");
    std::fs::write(&path, b"kept").unwrap();
    let mut doc = build_page(
        "<!doctype html><title>Upload</title><body>\
         <form id=f action=\"http://example.test/send\" method=\"post\" enctype=\"multipart/form-data\">\
         <input id=pick type=file name=avatar></form><script>\
         setTimeout(function () {\
           try { document.getElementById('pick').value = 'x'; } catch (e) {}\
           document.getElementById('f').requestSubmit();\
         }, 0);</script></body>",
        "http://example.test/form",
        None,
    );
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(Timestamp::ZERO);
    let input = doc.query_selector("#pick").unwrap().expect("file input");
    assert!(doc.attach_files(input, std::slice::from_ref(&path)));
    assert!(
        doc.tick(Instant::now() + Duration::from_secs(1)),
        "the script did not run"
    );
    let request = links
        .take_last_for(doc.id())
        .expect("the submit queued no navigation");
    let (content_type, body) = request.post.expect("a submit is a POST");
    let boundary = content_type
        .strip_prefix("multipart/form-data; boundary=")
        .unwrap_or_else(|| panic!("no boundary in {content_type}"));
    let body = String::from_utf8(body).unwrap();
    assert_eq!(
        body,
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"avatar\"; filename=\"keep.txt\"\r\n\
             Content-Type: text/plain\r\n\r\nkept\r\n--{boundary}--\r\n"
        )
    );
    std::fs::remove_file(&path).unwrap();
}

/// A chosen file is sent under its own name, never its directory, with its bytes as they are on
/// disk — bytes that are not UTF-8 included. The other encodings send the name alone.
#[test]
fn a_chosen_file_sends_its_name_and_bytes() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("file_fields");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("photo.bin");
    let bytes = [0x89, b'P', b'N', b'G', 0x00, 0xff, 0xfe, b'\r', b'\n'];
    std::fs::write(&path, bytes).unwrap();
    let data = FormData(vec![Entry {
        name: "avatar".into(),
        value: EntryValue::File(path.clone()),
    }]);

    let (content_type, body) = encode_form("multipart/form-data", &data);
    let boundary = content_type
        .strip_prefix("multipart/form-data; boundary=")
        .unwrap_or_else(|| panic!("no boundary in {content_type}"));
    let mut expected = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"avatar\"; filename=\"photo.bin\"\r\n\
         Content-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    expected.extend_from_slice(&bytes);
    expected.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    assert_eq!(body, expected);
    let dir_name = dir.to_string_lossy().into_owned();
    assert!(
        !String::from_utf8_lossy(&body).contains(&dir_name),
        "the file's directory leaked into the body"
    );

    let (_, body) = encode_form("application/x-www-form-urlencoded", &data);
    assert_eq!(String::from_utf8(body).unwrap(), "avatar=photo.bin");
    std::fs::remove_file(&path).unwrap();
}
