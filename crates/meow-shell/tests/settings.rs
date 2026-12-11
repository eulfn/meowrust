//! Full review, meow-shell low 6 (batch 9 S1-S3 and `home`): where the settings file is looked for, how it
//! is read, the `search` scheme, and the `home` every tab gets.

use std::ffi::OsString;
use std::path::PathBuf;

use meow_nav::Url;
use meow_shell::nav::{Navigator, Next};
use meow_shell::settings::{self, MAX_BYTES};

fn temp_dir(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("meow-{name}-{nanos}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn os(s: &str) -> Option<OsString> {
    Some(OsString::from(s))
}

#[test]
fn without_an_absolute_home_there_is_no_settings_file() {
    // S1: never the current directory, which may be a downloads folder.
    assert_eq!(settings::path_from(None, None), None);
    assert_eq!(settings::path_from(os(""), os("")), None);
    assert_eq!(settings::path_from(os("rel/config"), os("rel")), None);
    assert_eq!(
        settings::path_from(os("relative"), os("/home/u")),
        Some(PathBuf::from("/home/u/.config/meowrust/settings"))
    );
    assert_eq!(
        settings::path_from(os("/xdg"), os("/home/u")),
        Some(PathBuf::from("/xdg/meowrust/settings"))
    );
}

#[test]
fn the_read_is_bounded_and_takes_only_a_regular_file() {
    // S2: a directory (or a FIFO, which would block the start) is refused, and so is a huge file.
    let dir = temp_dir("settings-read");
    assert!(settings::read(&dir).is_err(), "a directory");
    assert!(matches!(settings::read(&dir.join("missing")), Ok(None)));

    let file = dir.join("settings");
    std::fs::write(&file, "zoom = 2\n").unwrap();
    let text = settings::read(&file).unwrap();
    assert_eq!(text.as_deref(), Some("zoom = 2\n"));

    let line = "# padding\n";
    let lines = usize::try_from(MAX_BYTES).unwrap() / line.len() + 1;
    std::fs::write(&file, line.repeat(lines)).unwrap();
    assert!(settings::read(&file).is_err(), "a file past MAX_BYTES");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_search_engine_must_be_https() {
    // S3: every typed search would go out in the clear.
    let (set, complaints) = settings::parse("search = http://s.test/find\n");
    assert_eq!(set.search, None);
    assert_eq!(complaints.len(), 1, "{complaints:?}");
    let (set, _) = settings::parse("search = https://s.test/find\nhome = http://h.test/\n");
    assert_eq!(set.search.unwrap().as_str(), "https://s.test/find");
    assert_eq!(set.home.unwrap().as_str(), "http://h.test/");
}

fn home_of(nav: &mut Navigator) -> Option<String> {
    match nav.home_next()? {
        Next::Load(load) => Some(load.url().to_string()),
        Next::Page(_) => None,
    }
}

#[test]
fn a_new_or_restored_tab_has_the_windows_home() {
    let dir = temp_dir("settings-home");
    let mut nav = Navigator::with_downloads(dir.clone(), dir.clone());
    nav.set_home(Url::parse("https://h.test/").unwrap());
    // New tabs and restored tabs are both made by `sibling`.
    let mut tab = nav.sibling();
    assert_eq!(home_of(&mut tab).as_deref(), Some("https://h.test/"));
    assert_eq!(tab.current(), None, "the new tab has no history");
    std::fs::remove_dir_all(&dir).ok();
}
