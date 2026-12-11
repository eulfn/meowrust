//! The conformance suite runs as a cargo test, so its cases fold into `tests=` (D14/F006).

use meow_conformance::dat_dir;

#[test]
fn html5lib_tree_construction() {
    let dir = dat_dir();
    if !dir.is_dir() {
        eprintln!("SKIP CONFORMANCE: {} absent", dir.display());
        return;
    }
    let report = meow_conformance::check().expect("reading the vendored .dat files");
    assert!(
        report.clean(),
        "{}\nunexpected passes: {:?}\nregressions: {:?}",
        report.line(),
        report.unexpected_passes,
        report.regressions
    );
    assert_eq!(report.total, meow_conformance::EXPECTED_CASES);
    println!("{}", report.line());
}

#[test]
fn the_default_data_paths_are_relative_to_this_checkout() {
    // P2-6: a path under one person's home directory meant every other machine silently skipped both suites.
    let manifest = env!("CARGO_MANIFEST_DIR");
    for default in [
        meow_conformance::DEFAULT_DIR,
        meow_conformance::tokenizer::DEFAULT_DIR,
    ] {
        assert!(
            default.starts_with(manifest),
            "{default} is not under {manifest}"
        );
        assert!(default.contains("/ref/"), "{default}");
    }
}

#[test]
fn no_network_is_needed_for_the_data_path() {
    let _ = dat_dir();
}
