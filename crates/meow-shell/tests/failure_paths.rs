//! R28 and R29 without a display: startup cases spawn the real binary, so the exit code and the
//! message on stderr are what a user sees. Nothing here needs a compositor, a GPU or the network
//! beyond a loopback socket (`R19`).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::thread;
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_meow-shell");

/// An absolute fixture path, so the child is not sensitive to the test's working directory.
fn fixture(relative: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
        .to_str()
        .expect("UTF-8 fixture path")
        .to_owned()
}

/// Runs `meow-shell` with no display and returns its output plus how long it took.
///
/// Every case below spawns a process, so the caller asserts the elapsed bound: `cargo test` has no
/// timeout, and a removed guard would otherwise wedge the suite instead of failing it.
fn run_shell(args: &[&str], extra_env: &[(&str, &str)]) -> (Output, Duration) {
    let mut command = Command::new(BIN);
    command
        .args(args)
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .env_remove("XDG_SESSION_TYPE")
        // The adapter probe honours `WGPU_BACKEND` and `WGPU_ADAPTER_NAME`, so clear both to keep
        // the machine's own environment out of the result; an individual test sets its own again.
        .env_remove("WGPU_BACKEND")
        .env_remove("WGPU_ADAPTER_NAME");
    for (key, value) in extra_env {
        command.env(key, value);
    }

    let started = Instant::now();
    let output = command.output().expect("spawn meow-shell");
    (output, started.elapsed())
}

/// The elapsed bound the brief asks for: asserted it returned within 5 s.
fn assert_returned_within_5s(elapsed: Duration) {
    assert!(
        elapsed < Duration::from_secs(5),
        "asserted it returned within 5 s, took {elapsed:?}"
    );
}

/// A non-zero exit that is neither a panic (101) nor a signal. `code()` is `None` when a signal
/// killed the process, so its absence is itself the no-signal assertion.
fn exit_code(output: &Output) -> i32 {
    output
        .status
        .code()
        .unwrap_or_else(|| panic!("killed by a signal, not an exit code: {}", output.status))
}

#[test]
fn with_no_display_it_names_a_cause_and_exits_non_zero() {
    let page = fixture("bench/pages/small.html");
    let (output, elapsed) = run_shell(&["--frames", "1", &page], &[]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_returned_within_5s(elapsed);
    // R28: non-zero, not 0, not a panic (101), not an abort/signal. Which cause is named depends
    // on the machine: a present adapter fails to build the event loop (winit's no-compositor
    // message), a machine without one fails the adapter probe. Both are a `meow-shell: …` line.
    let code = exit_code(&output);
    assert!(code != 0, "expected a non-zero exit, got 0");
    assert_ne!(code, 101, "the process panicked: {stderr}");
    assert!(
        stderr
            .lines()
            .any(|l| l.starts_with("meow-shell: ") && l.trim().len() > "meow-shell: ".len()),
        "stderr must name a cause: {stderr}"
    );
    assert!(
        !stderr.contains("panicked"),
        "the failure must not panic: {stderr}"
    );
}

#[test]
fn with_no_usable_adapter_it_names_the_adapter_and_exits_1() {
    // Forcing mechanism: this machine compiles in neither the Metal nor the DX12 backend, so
    // `WGPU_BACKEND=metal` makes `request_adapter` return `Err` on any Linux box, with no GPU,
    // display or network involved. The probe reads it through `WGPU_BACKEND`, the same variable
    // the renderer's own `initialize_adapter_from_env_or_default` reads.
    let page = fixture("bench/pages/small.html");
    let (output, elapsed) = run_shell(&["--frames", "1", &page], &[("WGPU_BACKEND", "metal")]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_returned_within_5s(elapsed);
    // R28's no-adapter half. No display is set, so this passes only because the adapter probe runs
    // before the event loop is built — otherwise winit's no-compositor message would appear.
    assert_eq!(exit_code(&output), 1, "expected exit 1, stderr: {stderr}");
    assert!(
        stderr.contains("no usable wgpu adapter:"),
        "stderr must name the missing adapter: {stderr}"
    );
    assert!(
        !stderr.contains("panicked"),
        "the failure must not panic: {stderr}"
    );
}

#[test]
fn a_bad_adapter_name_makes_the_probe_panic_and_that_is_a_named_exit_1() {
    // R28/T35: the probe selects through the same `initialize_adapter_from_env_or_default` the
    // renderer uses, and that call panics (wgpu's own `expect`) when `WGPU_ADAPTER_NAME` matches
    // nothing. The process-wide hook must turn that panic into `meow-shell: …` and exit 1 — this is
    // the only display-free proof that a panic on the window path never exits 101.
    let page = fixture("bench/pages/small.html");
    let (output, elapsed) = run_shell(&["--frames", "1", &page], &[("WGPU_ADAPTER_NAME", "nope")]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_returned_within_5s(elapsed);
    assert_eq!(exit_code(&output), 1, "stderr: {stderr}");
    assert!(
        stderr.lines().any(|l| l.starts_with("meow-shell: ")),
        "stderr must be the hook's own line: {stderr}"
    );
    // The payload is wgpu's message, so this names the probe as the panicker, not the event loop.
    assert!(
        stderr.contains("WGPU_ADAPTER_NAME"),
        "stderr must name the adapter variable, i.e. the probe panicked: {stderr}"
    );
    assert!(
        !stderr.contains("panicked"),
        "the hook must replace the default panic output: {stderr}"
    );
}

/// Answers exactly one request on a loopback socket with `response` and returns its URL.
fn serve(response: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}/", listener.local_addr().unwrap());

    thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept the one request");

        let mut request = Vec::new();
        let mut buf = [0u8; 1024];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            request.extend_from_slice(&buf[..n]);
        }

        stream
            .write_all(response.as_bytes())
            .expect("write the response");
    });

    url
}

#[test]
fn a_404_target_exits_1_naming_the_url_and_opens_no_window() {
    let url = serve(
        "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned(),
    );

    let (output, elapsed) = run_shell(&["--frames", "1", &url], &[]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_returned_within_5s(elapsed);
    // R29: the load fails before any window, exit 1, the target named, and nothing on stdout (the
    // window path's `rendered N frames` line is never reached).
    assert_eq!(exit_code(&output), 1, "stderr: {stderr}");
    assert!(stderr.contains(&url), "stderr must name the URL: {stderr}");
    assert!(
        stderr.contains("404"),
        "stderr must name the status: {stderr}"
    );
    assert!(
        output.stdout.is_empty(),
        "stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn a_missing_local_file_exits_1_naming_the_path() {
    let path = fixture("bench/pages/does-not-exist.html");

    let (output, elapsed) = run_shell(&["--frames", "1", &path], &[]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_returned_within_5s(elapsed);
    // R29: a missing file is a load error naming the path, before any window (T22 checked this by
    // hand; this is the test).
    assert_eq!(exit_code(&output), 1, "stderr: {stderr}");
    assert!(
        stderr.contains(&path),
        "stderr must name the path: {stderr}"
    );
    assert!(
        output.stdout.is_empty(),
        "stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
}

/// Answers one request with a body larger than `MAX_BODY_BYTES`, written in chunks and stopping
/// when the client — which refuses the body once it passes the cap — closes the socket.
fn serve_oversized() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let url = format!("http://{}/", listener.local_addr().unwrap());

    thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept the one request");

        let mut request = [0u8; 1024];
        let _ = stream.read(&mut request);

        let over = meow_net::MAX_BODY_BYTES + (1 << 20);
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {over}\r\nConnection: close\r\n\r\n"
        );

        let chunk = vec![b'a'; 1 << 16];
        let mut written = 0;
        while written < over && stream.write_all(&chunk).is_ok() {
            written += chunk.len();
        }
    });

    url
}

#[test]
fn a_body_over_the_cap_exits_1_naming_the_url_and_the_cap() {
    let url = serve_oversized();

    let (output, elapsed) = run_shell(&["--frames", "1", &url], &[]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let cap = meow_net::MAX_BODY_BYTES.to_string();

    // R29/R23: a body over the cap is refused whole, named with the URL and the limit, exit 1, and
    // no window. The transfer is 32 MiB of loopback traffic, so asserted it returned within 5 s.
    assert_returned_within_5s(elapsed);
    assert_eq!(exit_code(&output), 1, "stderr: {stderr}");
    assert!(stderr.contains(&url), "stderr must name the URL: {stderr}");
    assert!(stderr.contains(&cap), "stderr must name the cap: {stderr}");
    assert!(
        output.stdout.is_empty(),
        "stdout: {}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn no_target_reaches_the_window_instead_of_a_usage_error() {
    // A launch without a target shows the generated start page, so the command line is accepted:
    // the run only fails here because the test has no compositor — the same R28 failure any target
    // would hit — and nothing on the start page is fetched.
    let (output, elapsed) = run_shell(&[], &[]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_returned_within_5s(elapsed);
    assert_ne!(exit_code(&output), 2, "stderr: {stderr}");
    assert!(!stderr.contains("usage:"), "stderr: {stderr}");
    assert_eq!(exit_code(&output), 1, "stderr: {stderr}");
    assert!(has_shell_error(&stderr), "stderr: {stderr}");
}

/// Some line of `stderr` is the shell's own error. Not the first line: Mesa may print a driver
/// warning before it (`MESA-INTEL: warning: Haswell Vulkan support is incomplete`).
fn has_shell_error(stderr: &str) -> bool {
    stderr.lines().any(|l| l.starts_with("meow-shell: "))
}

#[test]
fn a_driver_warning_before_the_error_line_is_tolerated() {
    let stderr =
        "MESA-INTEL: warning: Haswell Vulkan support is incomplete\nmeow-shell: no display\n";
    assert!(has_shell_error(stderr));
    assert!(!has_shell_error(
        "MESA-INTEL: warning: meow-shell: not at line start\n"
    ));
}

#[test]
fn a_non_numeric_frame_count_is_a_usage_error() {
    let page = fixture("bench/pages/small.html");
    let (output, elapsed) = run_shell(&["--frames", "x", &page], &[]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_returned_within_5s(elapsed);
    assert_eq!(exit_code(&output), 2, "stderr: {stderr}");
    assert!(stderr.contains("usage:"), "stderr: {stderr}");
}

#[test]
fn window_present_result() {
    use meow_shell::exit::WindowExit;

    const CASE: &str = "MEOW_TEST_WINDOW_RESULT";
    if let Ok(case) = std::env::var(CASE) {
        let run = WindowExit::default();
        let mut stops = 0;
        let mut drawn = 0;
        let html = "<body style='background:blue'>frame</body>";
        let mut doc = meow_shell::build_document(html, "file:///page.html", None);
        doc.viewport_mut().window_size = (640, 480);
        doc.resolve_at_time_origin();
        let present = |frame| match (case.as_str(), frame) {
            ("present", 2) => Err("surface texture unavailable"),
            _ => Ok(()),
        };
        for frame in 1..=2 {
            let mut scene = anyrender::Scene::new();
            blitz_paint::paint_scene(&mut scene, &mut doc, 1.0, 640, 480, 0, 0);
            assert!(!scene.commands.is_empty());
            if !run.after_present(present(frame), || stops += 1) {
                break;
            }
            drawn += 1;
        }
        if case == "present" {
            assert_eq!((drawn, stops), (1, 1));
        } else {
            assert_eq!((drawn, stops), (2, 0));
        }
        let result = match case.as_str() {
            "lost" => Err("broken pipe".to_owned()),
            _ => Ok(()),
        };
        let code = run.finish(result);
        assert_eq!(code == std::process::ExitCode::SUCCESS, case == "ok");
        std::process::exit(i32::from(code == std::process::ExitCode::FAILURE));
    }

    for (case, expected, message) in [
        ("ok", 0, ""),
        ("lost", 1, "meow-shell: compositor lost: broken pipe\n"),
        (
            "present",
            1,
            "meow-shell: present failed: surface texture unavailable\n",
        ),
    ] {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "failure_paths::window_present_result",
                "--nocapture",
            ])
            .env(CASE, case)
            .output()
            .unwrap();
        assert_eq!(exit_code(&output), expected, "{case}: {output:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!stderr.contains("panicked"), "{stderr}");
        let errors: Vec<_> = stderr
            .lines()
            .filter(|l| l.starts_with("meow-shell: "))
            .collect();
        assert_eq!(errors, message.lines().collect::<Vec<_>>());
    }
}
