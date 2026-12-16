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
    let loaded = match meow_net::load(target) {
        Ok(loaded) => loaded,
        Err(error) => {
            eprintln!("meow: {error}");
            return ExitCode::from(1);
        }
    };

    let mut out = BufWriter::new(io::stdout().lock());
    let printed = meow_cli::dump(&loaded.bytes, loaded.charset.as_deref(), &mut out)
        .and_then(|title| {
            let title = title
                .as_deref()
                .map_or("(none)".into(), meow_cli::escape_controls);
            writeln!(out, "title: {title}").map_err(meow_cli::DumpError::from)
        })
        .and_then(|()| out.flush().map_err(meow_cli::DumpError::from));
    if let Err(error) = printed {
        eprintln!("meow: {error}");
        return ExitCode::from(1);
    }

    ExitCode::SUCCESS
}
