//! Fetching alone, without parsing, so scripts/bench.sh can time the `fetch` stage.

use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(target) = std::env::args().nth(1) else {
        eprintln!("usage: fetch_bench <path|url>");
        return ExitCode::from(2);
    };

    match meow_net::load(&target) {
        Ok(loaded) => {
            println!("bytes={}", loaded.bytes.len());
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("{err}");
            ExitCode::from(1)
        }
    }
}
