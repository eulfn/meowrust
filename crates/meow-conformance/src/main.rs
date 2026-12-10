//! CLI entry point for the gate's two conformance lines: the html5lib tree-construction count
//! (`CONFORMANCE ok html5lib=<passed>/<total>`) and the html5lib tokenizer count
//! (`CONFORMANCE ok html5lib-tokenizer=<passed>/<total>`). Either suite prints a `SKIP CONFORMANCE`
//! line instead when its vendored files are absent.

use std::process::ExitCode;

use meow_conformance::tokenizer::{ENV_DIR as TOKENIZER_ENV_DIR, tokenizer_dir};
use meow_conformance::{ENV_DIR, dat_dir};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let flag = |name: &str| args.iter().any(|arg| arg == name);
    let value_of = |name: &str| {
        args.iter()
            .position(|arg| arg == name)
            .and_then(|at| args.get(at + 1))
            .cloned()
    };

    // The tokenizer suite's own flags first: they do not need the WPT tree-construction data.
    if flag("--tokenizer-baseline") {
        return report(meow_conformance::tokenizer::failures());
    }
    if let Some(id) = value_of("--tokenizer-show") {
        return report(meow_conformance::tokenizer::show(&id));
    }

    let dir = dat_dir();
    let skipped = !dir.is_dir();
    if skipped {
        println!(
            "SKIP CONFORMANCE html5lib=0/0: {} absent (set {ENV_DIR} to the WPT resources dir)",
            dir.display()
        );
    } else if let Some(id) = value_of("--show") {
        return report(meow_conformance::show(&id));
    } else if flag("--causes") {
        return match meow_conformance::causes() {
            Ok(rows) => {
                println!("{:>5}  cause", "count");
                for (cause, count) in rows {
                    println!("{count:>5}  {cause}");
                }
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("CONFORMANCE fail: {error}");
                ExitCode::FAILURE
            }
        };
    } else if flag("--baseline") {
        return report(meow_conformance::failures());
    }

    let mut clean = true;
    if !skipped {
        match meow_conformance::check() {
            Ok(tree) => {
                println!("{}", tree.line());
                clean &= tree.clean();
                for id in &tree.unexpected_passes {
                    eprintln!("unexpected pass: {id}");
                }
                for regression in &tree.regressions {
                    eprintln!("regression: {regression}");
                }
            }
            Err(error) => {
                println!("CONFORMANCE fail: {error}");
                return ExitCode::FAILURE;
            }
        }
    }

    let tokenizer_dir = tokenizer_dir();
    if !tokenizer_dir.is_dir() {
        println!(
            "SKIP CONFORMANCE html5lib-tokenizer=0/0: {} absent (set {TOKENIZER_ENV_DIR} to the \
             html5lib-tests tokenizer dir)",
            tokenizer_dir.display()
        );
    } else {
        match meow_conformance::tokenizer::check() {
            Ok(tokens) => {
                println!("{}", tokens.line());
                clean &= tokens.clean();
                for id in &tokens.unexpected_passes {
                    eprintln!("unexpected pass: {id}");
                }
                for regression in &tokens.regressions {
                    eprintln!("regression: {regression}");
                }
            }
            Err(error) => {
                println!("CONFORMANCE fail html5lib-tokenizer: {error}");
                return ExitCode::FAILURE;
            }
        }
    }

    if clean {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Prints a diagnostic run's output (a baseline or a show), which never counts as a gate result.
fn report(result: Result<String, String>) -> ExitCode {
    match result {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("CONFORMANCE fail: {error}");
            ExitCode::FAILURE
        }
    }
}
