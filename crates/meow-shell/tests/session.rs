//! D84: the saved session (open tab URLs) round-trips, is written atomically, and a corrupt or empty
//! file is no session rather than an error that stops the window.

use std::path::PathBuf;

use meow_shell::session::Session;

/// A data home of this test's own.
fn home(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("meow-session-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_saved_session_round_trips_in_order() {
    let home = home("round-trip");
    let session = Session::for_data_home(&home);
    let urls = vec![
        "https://a.example/".to_owned(),
        "https://b.example/page?q=1".to_owned(),
    ];
    session.save(&urls);
    assert_eq!(session.load(), urls);

    // Atomic: the finished file is the only one left, never the temp file it was written through.
    let names: Vec<String> = std::fs::read_dir(home.join("meowrust"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["session".to_owned()], "{names:?}");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn an_empty_or_missing_file_is_no_session() {
    let home = home("empty");
    let session = Session::for_data_home(&home);
    // Missing entirely.
    assert!(session.load().is_empty());
    // Present but empty.
    std::fs::create_dir_all(home.join("meowrust")).unwrap();
    std::fs::write(session.path(), b"").unwrap();
    assert!(session.load().is_empty());
    // Saving nothing removes the file, so a launch with no tabs opens the start page.
    session.save(&[]);
    assert!(!session.path().exists());
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_corrupt_file_is_no_session() {
    let home = home("corrupt");
    let session = Session::for_data_home(&home);
    std::fs::create_dir_all(home.join("meowrust")).unwrap();

    // Not text at all: unreadable, so there is nothing to reopen.
    std::fs::write(session.path(), b"\xff\xfe\x00garbage").unwrap();
    assert!(session.load().is_empty());

    // Text, but not a session: every line that is not an http(s) URL is dropped, and a NUL or a
    // local path is never handed to the window.
    std::fs::write(
        session.path(),
        "not a url\nfile:///etc/passwd\nmeow://start\njavascript:alert(1)\nhttps://ok.example/\n\x00\n",
    )
    .unwrap();
    assert_eq!(session.load(), vec!["https://ok.example/".to_owned()]);
    let _ = std::fs::remove_dir_all(&home);
}
