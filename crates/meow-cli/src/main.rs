//! `meow dump <url|file>`: argv, loading, printing, exit codes. The parse lives in the library.

use std::io::{self, BufWriter, Write};
use std::process::ExitCode;

const USAGE: &str = "usage: meow dump <url|file>";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match (args.next().as_deref(), args.next(), args.next()) {
        (Some("dump"), Some(target), None) => dump(&target),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn dump(target: &str) -> ExitCode {
    let bytes = match meow_net::load(target) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("meow: {error}");
            return ExitCode::from(1);
        }
    };

    let (tree, title) = meow_cli::tree(&bytes);
    let title = title.as_deref().unwrap_or("(none)");

    let mut out = BufWriter::new(io::stdout().lock());
    let written = out
        .write_all(tree.as_bytes())
        .and_then(|()| writeln!(out, "title: {title}"))
        .and_then(|()| out.flush());
    if let Err(error) = written {
        eprintln!("meow: writing to stdout: {error}");
        return ExitCode::from(1);
    }

    ExitCode::SUCCESS
}
