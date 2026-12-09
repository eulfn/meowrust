//! `meow_net::load` alone, without parsing, so scripts/bench.sh can time the `load` stage. The bench
//! pages are local files, so this measures a file read and process start-up, not the network.

use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(target) = std::env::args().nth(1) else {
        eprintln!("usage: load_bench <path|url>");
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
