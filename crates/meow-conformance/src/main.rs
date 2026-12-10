//! CLI entry point for the gate's `CONFORMANCE ok html5lib=<passed>/<total>` step.

use std::process::ExitCode;

use meow_conformance::{ENV_DIR, dat_dir, failures};

fn main() -> ExitCode {
    let dir = dat_dir();
    if !dir.is_dir() {
        println!(
            "SKIP CONFORMANCE html5lib=0/0: {} absent (set {ENV_DIR} to the WPT resources dir)",
            dir.display()
        );
        return ExitCode::SUCCESS;
    }
    if std::env::args().any(|arg| arg == "--baseline") {
        return match failures() {
            Ok(out) => {
                print!("{out}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("CONFORMANCE fail: {error}");
                ExitCode::FAILURE
            }
        };
    }
    match meow_conformance::check() {
        Ok(report) => {
            println!("{}", report.line());
            if !report.clean() {
                for id in &report.unexpected_passes {
                    eprintln!("unexpected pass: {id}");
                }
                for regression in &report.regressions {
                    eprintln!("regression: {regression}");
                }
            }
            if report.clean() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(error) => {
            println!("CONFORMANCE fail: {error}");
            ExitCode::FAILURE
        }
    }
}
