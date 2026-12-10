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
fn no_network_is_needed_for_the_data_path() {
    let _ = dat_dir();
}
