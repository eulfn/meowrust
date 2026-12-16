//! A launch on a local file records the file it read, not a host reading of its bare name (D193).

use meow_shell::nav::{Navigator, fetch_page};

mod common;

use common::TmpDir;

#[test]
fn a_file_start_target_is_recorded_as_the_file_it_opened() {
    let dir = TmpDir::new("local-target");
    std::fs::write(dir.join("index.html"), "<title>local</title><p>hello</p>").expect("the file");
    std::env::set_current_dir(&dir).expect("the working directory");

    // `meow-shell index.html`: the launch target is read from disk, so the page's own URL is its file.
    let fetched = fetch_page("index.html").expect("the file reads");
    let mut nav = Navigator::new(dir.path().to_path_buf());
    nav.start(&fetched.final_url);
    let recorded = nav.current().cloned().expect("a history entry");
    assert_eq!(
        recorded.scheme(),
        "file",
        "a local file was recorded as {recorded}"
    );

    // The recorded address is what the session saves and the address bar shows, so it must name the
    // same file when it is loaded again.
    let again = meow_net::load_document(recorded.as_ref()).expect("the recorded address loads");
    assert_eq!(
        again.final_url,
        recorded.to_string(),
        "the recorded address names another file"
    );
    assert!(
        String::from_utf8_lossy(&again.loaded.bytes).contains("hello"),
        "the recorded address loaded another body"
    );

    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).expect("restore the working directory");
}
