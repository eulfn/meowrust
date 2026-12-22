//! R26's window path, driven from the test suite (T25).
//!
//! `scripts/headless_window.sh` (T23) is the accepted end-to-end proof, but nothing in `cargo test`
//! opened the window. This file does: it starts its own headless weston on a private socket, runs
//! `meow-shell --frames 2` against it, and asserts R26's contract — exit 0 and one `rendered 2
//! frames` line. The GPU is only *reported*, never required: a `DeviceType::Cpu` adapter (llvmpipe)
//! must pass here, because the suite has to run on a machine with no GPU; the GPU claim belongs to
//! `scripts/headless_window.sh`, which fails on a CPU adapter by design (R30a). Every step that can
//! hang is bounded by a deadline, and nothing here touches the network (R19).

use std::fs::{self, File};
use std::io::{self, Write};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

mod common;

/// The real binary, built by cargo for this integration test.
const BIN: &str = env!("CARGO_BIN_EXE_meow-shell");

/// The exact skip line the brief prescribes.
const SKIP_LINE: &str = "SKIP: weston not found, window path not tested";

/// How long weston gets to create its socket before the run is treated as "no compositor".
const SOCKET_DEADLINE: Duration = Duration::from_secs(15);
/// The bound on `meow-shell` itself: a window that never gets a frame callback must not hang.
const RUN_DEADLINE: Duration = Duration::from_secs(30);
/// The bound the brief asks a single test to hold: no test here may run longer than this.
const OVERALL_DEADLINE: Duration = Duration::from_secs(60);
/// The short bound the deadline proof uses against a target that never yields.
const WEDGE_DEADLINE: Duration = Duration::from_secs(5);

/// One line straight to the process's stdout, bypassing libtest's per-test capture, so a skip (or
/// the reported adapter) is visible in a plain `cargo test` run rather than a silent pass.
fn note(line: &str) {
    let _ = writeln!(io::stdout(), "{line}");
}

/// An absolute fixture path under the workspace, independent of the test's working directory.
fn fixture(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

/// A fresh, short-named, 0700 private directory under `/tmp`. Deliberately not `$TMPDIR`: the
/// Wayland socket path must stay far below the 108-byte `sun_path` limit, or weston refuses to start.
fn runtime_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    // create_dir fails on an existing path, so a stale or planted name is never reused: try the next.
    loop {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = PathBuf::from(format!("/tmp/mwt.{}.{tag}.{seq}", std::process::id()));
        match fs::create_dir(&dir) {
            Ok(()) => {
                fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))
                    .expect("chmod 0700 the runtime dir");
                return dir;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => panic!("create the runtime dir: {e}"),
        }
    }
}

/// A headless weston on its own socket. It is killed (only it) on drop, so a panicking test still
/// stops the compositor it started — never a `pkill weston`.
struct Compositor {
    child: Child,
    runtime_dir: PathBuf,
    socket_name: String,
}

impl Compositor {
    fn runtime_dir_str(&self) -> &str {
        self.runtime_dir.to_str().expect("UTF-8 runtime dir")
    }

    /// True while the compositor is still running under the shell.
    fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Compositor {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.runtime_dir);
    }
}

/// Start weston headless, or `None` when it is not on `PATH` or does not come up — the brief's two
/// skip conditions. `None` must never be read as success: the caller prints [`SKIP_LINE`] and
/// returns, so a test can never fail for "no compositor" reasons.
fn start_compositor() -> Option<Compositor> {
    // `weston --version` is the PATH probe: a `NotFound` spawn or a non-zero exit means skip.
    let present = Command::new("weston")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !present {
        return None;
    }

    let dir = runtime_dir("weston");
    let socket_name = "w".to_owned();
    let log_path = dir.join("weston.log");
    let log = File::create(&log_path).expect("create the weston log");

    let mut child = match Command::new("weston")
        .args([
            "--backend=headless",
            "--renderer=gl",
            "--socket",
            &socket_name,
            "--no-config",
        ])
        .env("XDG_RUNTIME_DIR", &dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(log))
        .spawn()
    {
        Ok(child) => child,
        Err(_) => {
            let _ = fs::remove_dir_all(&dir);
            return None;
        }
    };

    let socket = dir.join(&socket_name);
    let deadline = Instant::now() + SOCKET_DEADLINE;
    // Wait for the socket file, not a blind sleep; a weston that dies first is caught here too.
    loop {
        if fs::metadata(&socket).is_ok_and(|meta| meta.file_type().is_socket()) {
            return Some(Compositor {
                child,
                runtime_dir: dir,
                socket_name,
            });
        }
        if !matches!(child.try_wait(), Ok(None)) || Instant::now() >= deadline {
            break;
        }
        sleep(Duration::from_millis(20));
    }

    // It did not come up. This is a skip, not a failure: name why on stderr so the cause is visible,
    // but keep stdout to the one prescribed SKIP line.
    let _ = child.kill();
    let _ = child.wait();
    if let Ok(log) = fs::read_to_string(&log_path) {
        eprintln!(
            "weston did not create {} within {SOCKET_DEADLINE:?}; its log:\n{log}",
            socket.display()
        );
    }
    let _ = fs::remove_dir_all(&dir);
    None
}

/// The outcome of one `meow-shell` run, bounded by a deadline.
struct Run {
    /// `None` when the deadline fired and the child was killed.
    status: Option<ExitStatus>,
    stdout: String,
    stderr: String,
    elapsed: Duration,
}

impl Run {
    fn timed_out(&self) -> bool {
        self.status.is_none()
    }

    fn exit_code(&self) -> i32 {
        self.status
            .as_ref()
            .expect("a completed run has a status")
            .code()
            .unwrap_or_else(|| panic!("killed by a signal, not an exit code"))
    }
}

/// Run `meow-shell` with stdout/stderr captured to files (no pipe to fill) and a hard deadline: on
/// expiry the child is killed and `status` is left `None`, so a hang becomes a failed assertion in
/// the caller rather than a wedged suite.
fn run_shell(args: &[&str], env: &[(&str, &str)], deadline: Duration, dir: &Path) -> Run {
    let stdout_path = dir.join("shell.stdout");
    let stderr_path = dir.join("shell.stderr");
    let stdout_file = File::create(&stdout_path).expect("create the stdout log");
    let stderr_file = File::create(&stderr_path).expect("create the stderr log");

    let mut command = Command::new(BIN);
    command
        .args(args)
        // Keep the machine's own session out of the result: the run must use the compositor under
        // test, never an ambient one, and the adapter probe must not be steered by the environment.
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .env_remove("XDG_SESSION_TYPE")
        .env_remove("WGPU_BACKEND")
        .env_remove("WGPU_ADAPTER_NAME")
        .env_remove("VK_LOADER_DRIVERS_SELECT")
        .env_remove("VK_LOADER_DRIVERS_DISABLE")
        .env_remove("VK_DRIVER_FILES")
        .env_remove("VK_ICD_FILENAMES")
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout_file))
        .stderr(Stdio::from(stderr_file));
    for (key, value) in env {
        command.env(key, value);
    }

    let started = Instant::now();
    let mut child = command.spawn().expect("spawn meow-shell");
    let status = loop {
        match child.try_wait().expect("wait for meow-shell") {
            Some(status) => break Some(status),
            None if started.elapsed() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            None => sleep(Duration::from_millis(20)),
        }
    };
    let elapsed = started.elapsed();

    Run {
        status,
        stdout: fs::read_to_string(&stdout_path).unwrap_or_default(),
        stderr: fs::read_to_string(&stderr_path).unwrap_or_default(),
        elapsed,
    }
}

#[test]
fn the_window_opens_under_a_private_compositor_and_renders_two_frames() {
    let began = Instant::now();
    let Some(mut compositor) = start_compositor() else {
        // Not a silent pass: the prescribed line says exactly why nothing was tested.
        note(SKIP_LINE);
        return;
    };

    let page = fixture("bench/pages/medium.html");
    let page = page.to_str().expect("UTF-8 fixture path");

    let run = run_shell(
        &["--frames", "2", page],
        &[
            ("XDG_RUNTIME_DIR", compositor.runtime_dir_str()),
            ("WAYLAND_DISPLAY", compositor.socket_name.as_str()),
        ],
        RUN_DEADLINE,
        &compositor.runtime_dir,
    );

    // A compositor that died under the run is not the shell's failure to report.
    assert!(compositor.alive(), "weston died during the run");

    assert!(
        !run.timed_out(),
        "meow-shell did not exit within {RUN_DEADLINE:?}; stderr: {}",
        run.stderr
    );
    assert_eq!(run.exit_code(), 0, "stderr: {}", run.stderr);

    // R26: parse the `rendered <N> frames` line's count rather than string-matching the whole line,
    // so a future extra stdout line does not break the claim; assert exactly one and N == 2.
    let counts: Vec<u32> = run
        .stdout
        .lines()
        .filter_map(|line| {
            line.strip_prefix("rendered ")?
                .strip_suffix(" frames")?
                .parse()
                .ok()
        })
        .collect();
    assert_eq!(counts, vec![2], "stdout: {}", run.stdout);

    // R26/R30: exactly one `adapter: ` line, reported but not required. A `DeviceType::Cpu`
    // (llvmpipe) adapter must pass here — this suite has to run on a machine with no GPU, so the
    // GPU claim stays with `scripts/headless_window.sh`, which fails on a CPU adapter by design
    // (R30a, M2 code-review finding 3). That split is deliberate; do not tighten this assertion.
    let adapters: Vec<&str> = run
        .stdout
        .lines()
        .filter(|line| line.starts_with("adapter: "))
        .collect();
    assert_eq!(
        adapters.len(),
        1,
        "expected exactly one 'adapter: ' line, stdout: {}",
        run.stdout
    );
    note(adapters[0]);

    assert!(
        began.elapsed() < OVERALL_DEADLINE,
        "asserted the whole run returned within {OVERALL_DEADLINE:?}, took {:?}",
        began.elapsed()
    );
}

/// An X server the GPU cannot present to (no DRI3: Xvfb here, VNC, `ssh -X`) still gets a window, drawn by
/// the software renderer. With the GPU's driver loaded alone there was nothing that could draw in it.
#[test]
fn the_window_opens_on_an_x_server_the_gpu_cannot_present_to() {
    let dir = common::TmpDir::new("x11-window");
    let number = dir.join("display");
    // The shell passes Xvfb a file to write its display number to; `exec` keeps the pid ours to kill.
    let Ok(mut server) = Command::new("sh")
        .args([
            "-c",
            "command -v Xvfb >/dev/null || exit 9; exec Xvfb -displayfd 3 -screen 0 800x600x24 3>\"$0\"",
        ])
        .arg(&number)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        note("SKIP: no shell to start Xvfb with");
        return;
    };
    let began = Instant::now();
    let display = loop {
        let text = fs::read_to_string(&number).unwrap_or_default();
        if text.ends_with('\n') {
            break Some(format!(":{}", text.trim()));
        }
        if server.try_wait().expect("wait for Xvfb").is_some()
            || began.elapsed() > Duration::from_secs(10)
        {
            break None;
        }
        sleep(Duration::from_millis(20));
    };
    let Some(display) = display else {
        let _ = server.kill();
        let _ = server.wait();
        note("SKIP: Xvfb is not installed or did not start");
        return;
    };

    let page = fixture("bench/pages/medium.html");
    let private = dir.to_str().expect("UTF-8 test dir");
    let run = run_shell(
        &["--frames", "2", page.to_str().expect("UTF-8 fixture path")],
        &[
            ("DISPLAY", display.as_str()),
            ("XDG_RUNTIME_DIR", private),
            ("XDG_DATA_HOME", private),
            ("XDG_CONFIG_HOME", private),
            ("XDG_CACHE_HOME", private),
            ("XDG_STATE_HOME", private),
        ],
        RUN_DEADLINE,
        &dir,
    );
    let _ = server.kill();
    let _ = server.wait();

    assert!(!run.timed_out(), "stderr: {}", run.stderr);
    assert_eq!(run.exit_code(), 0, "stderr: {}", run.stderr);
    assert!(
        run.stdout.contains("rendered 2 frames"),
        "stdout: {}",
        run.stdout
    );
}

/// What a person feels is not the whole run but the first frame: time to first paint. A `--frames`
/// run prints `first frame <ms> ms` — whole milliseconds, never 0 — immediately before the
/// `rendered` line, so the number measures the first paint instead of the survey's whole-run wall.
#[test]
fn the_first_frame_reports_its_time_before_the_rendered_line() {
    let began = Instant::now();
    let Some(mut compositor) = start_compositor() else {
        note(SKIP_LINE);
        return;
    };

    let page = fixture("bench/pages/medium.html");
    let page = page.to_str().expect("UTF-8 fixture path");

    let run = run_shell(
        &["--frames", "2", page],
        &[
            ("XDG_RUNTIME_DIR", compositor.runtime_dir_str()),
            ("WAYLAND_DISPLAY", compositor.socket_name.as_str()),
        ],
        RUN_DEADLINE,
        &compositor.runtime_dir,
    );

    assert!(compositor.alive(), "weston died during the run");
    assert!(
        !run.timed_out(),
        "meow-shell did not exit within {RUN_DEADLINE:?}; stderr: {}",
        run.stderr
    );
    assert_eq!(run.exit_code(), 0, "stderr: {}", run.stderr);

    let lines: Vec<&str> = run.stdout.lines().collect();
    let first_frames: Vec<&&str> = lines
        .iter()
        .filter(|line| line.starts_with("first frame "))
        .collect();
    assert_eq!(
        first_frames.len(),
        1,
        "expected exactly one 'first frame <ms> ms' line, stdout: {}",
        run.stdout
    );
    let ms: u64 = first_frames[0]
        .strip_prefix("first frame ")
        .and_then(|rest| rest.strip_suffix(" ms"))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("unparseable first-frame line: {:?}", first_frames[0]));
    assert!(
        ms > 0,
        "the first frame took {ms} ms, stdout: {}",
        run.stdout
    );

    let at = lines
        .iter()
        .position(|line| line.starts_with("first frame "))
        .expect("the line was found above");
    let rendered_at = lines
        .iter()
        .position(|line| line.starts_with("rendered "))
        .unwrap_or_else(|| panic!("no `rendered` line, stdout: {}", run.stdout));
    assert!(
        at < rendered_at,
        "`first frame` must come before `rendered`, stdout: {}",
        run.stdout
    );

    assert!(
        began.elapsed() < OVERALL_DEADLINE,
        "asserted the whole run returned within {OVERALL_DEADLINE:?}, took {:?}",
        began.elapsed()
    );
}

/// Removes the directory on drop, so a failed assertion leaves nothing behind.
struct DirGuard(PathBuf);

impl Drop for DirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_compositor_that_never_answers_is_killed_at_the_deadline_not_left_to_wedge_the_suite() {
    // Not a meow-shell defect: a fake compositor accepts the connection and never speaks, so any
    // Wayland client blocks in its first roundtrip. This pins that run_shell's deadline kills a
    // hang and reports a timeout (without it this test wedges instead of failing).
    let dir = runtime_dir("wedge");
    let _cleanup = DirGuard(dir.clone());
    let listener = UnixListener::bind(dir.join("w")).expect("bind the fake compositor socket");
    // Accept and hold every connection open, silent, until the test ends.
    let held = std::thread::spawn(move || listener.incoming().flatten().collect::<Vec<_>>());
    let page = fixture("bench/pages/small.html");
    let page = page.to_str().expect("UTF-8 fixture path");

    let began = Instant::now();
    let run = run_shell(
        &["--frames", "2", page],
        &[
            ("XDG_RUNTIME_DIR", dir.to_str().expect("UTF-8 dir")),
            ("WAYLAND_DISPLAY", "w"),
        ],
        WEDGE_DEADLINE,
        &dir,
    );

    // Without a wgpu adapter (no GPU, no Vulkan loader) the shell exits at once with this message,
    // before it ever reaches the compositor, so the deadline cannot be exercised: say so visibly.
    if !run.timed_out() && run.stderr.contains("no usable wgpu adapter") {
        drop(held);
        note("SKIP: no usable wgpu adapter, compositor deadline not tested");
        return;
    }

    assert!(
        run.timed_out(),
        "the run must be killed at the deadline instead of exiting; exited {:?} in {:?}; stderr: {}",
        run.status,
        run.elapsed,
        run.stderr
    );
    assert!(
        began.elapsed() < Duration::from_secs(30),
        "the deadline did not fire; took {:?}",
        began.elapsed()
    );

    drop(held); // detached: the thread ends with the test process
}

/// D94: the window must keep painting while a server stalls. This serves one page that sends itself
/// (a meta refresh) to the same server, which reads that second request and then says nothing for
/// [`STALL_HOLD`]. A fetch on the UI thread would block the event loop in that read and be killed at
/// the deadline; the load runs on a worker, so the shell renders its frames and exits first.
const STALL_HOLD: Duration = Duration::from_secs(60);

#[test]
fn a_page_that_sends_itself_to_a_stalling_server_does_not_freeze_the_window() {
    let began = Instant::now();
    let Some(mut compositor) = start_compositor() else {
        note(SKIP_LINE);
        return;
    };

    // Bind first: the page body has to carry the stalling URL, and that needs the port.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().unwrap());
    let page_url = format!("{base}/page");
    let slow_url = format!("{base}/slow");
    let body = format!(
        "<!doctype html><meta http-equiv=refresh content=\"0;url={slow_url}\"><p>start</p>"
    );
    // One thread: answer the first request, then hold every later one silent. It outlives the test
    // process like the wedge proof's thread; nothing waits on it.
    std::thread::spawn(move || {
        use std::io::Read as _;
        let mut first = true;
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request);
            if first {
                first = false;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(head.as_bytes());
                let _ = socket.write_all(body.as_bytes());
                let _ = socket.flush();
            } else {
                std::thread::sleep(STALL_HOLD);
            }
        }
    });

    let run = run_shell(
        &["--frames", "3", &page_url],
        &[
            ("XDG_RUNTIME_DIR", compositor.runtime_dir_str()),
            ("WAYLAND_DISPLAY", compositor.socket_name.as_str()),
        ],
        RUN_DEADLINE,
        &compositor.runtime_dir,
    );

    assert!(compositor.alive(), "weston died during the run");
    // The discriminating claim: a stalled fetch did not block the event loop. Had it, the run would
    // still be inside the read when the deadline fired.
    assert!(
        !run.timed_out(),
        "the window did not finish while a server stalled (killed after {RUN_DEADLINE:?}); stderr: {}",
        run.stderr
    );
    // Without a wgpu adapter the shell exits before it ever opens the window: say so, do not fail.
    if run.stderr.contains("no usable wgpu adapter") {
        note("SKIP: no usable wgpu adapter, stalled-server proof not run");
        return;
    }
    assert_eq!(run.exit_code(), 0, "stderr: {}", run.stderr);

    let counts: Vec<u32> = run
        .stdout
        .lines()
        .filter_map(|line| {
            line.strip_prefix("rendered ")
                .and_then(|rest| rest.strip_suffix(" frames"))
                .and_then(|n| n.parse().ok())
        })
        .collect();
    assert_eq!(
        counts,
        vec![3],
        "the frames after the stalled load started must still render; stdout: {}",
        run.stdout
    );

    assert!(
        began.elapsed() < OVERALL_DEADLINE,
        "the whole run finished within {OVERALL_DEADLINE:?}, took {:?}",
        began.elapsed()
    );
}

/// batch-6 T3: a launch with no target reopens the saved session, and a saved tab whose server stalls
/// must not hold up the window. Every saved tab used to be fetched in turn before the window existed,
/// so a dead network meant minutes with nothing on screen; now the window opens on the start page and
/// the tabs load behind it.
#[test]
fn a_stalled_saved_tab_does_not_hold_up_the_window() {
    let began = Instant::now();
    let Some(mut compositor) = start_compositor() else {
        note(SKIP_LINE);
        return;
    };

    // The saved tab's server reads the request and then says nothing for a minute.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let slow = format!("http://{}/slow", listener.local_addr().unwrap());
    let (touched_tx, touched_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        use std::io::Read as _;
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request);
            let _ = touched_tx.send(());
            std::thread::sleep(Duration::from_secs(60));
        }
    });

    // Private data and state homes: the session on disk is this test's, and no crash report from the
    // machine's own home can hold it back.
    let dir = runtime_dir("restore");
    let _cleanup = DirGuard(dir.clone());
    let data = dir.join("data");
    std::fs::create_dir_all(data.join("meowrust")).expect("the data home");
    std::fs::write(data.join("meowrust/session"), format!("{slow}\n")).expect("the session file");
    let state = dir.join("state");
    std::fs::create_dir_all(&state).expect("the state home");

    // No target: the launch restores. The frames are the window working while the tab is still waiting.
    let run = run_shell(
        &["--frames", "5"],
        &[
            ("XDG_RUNTIME_DIR", compositor.runtime_dir_str()),
            ("WAYLAND_DISPLAY", compositor.socket_name.as_str()),
            ("XDG_DATA_HOME", data.to_str().expect("UTF-8 data home")),
            ("XDG_STATE_HOME", state.to_str().expect("UTF-8 state home")),
        ],
        RUN_DEADLINE,
        &dir,
    );

    assert!(compositor.alive(), "weston died during the run");
    assert!(
        !run.timed_out(),
        "the window waited on a saved tab's stalled server (killed after {RUN_DEADLINE:?}); stderr: {}",
        run.stderr
    );
    if run.stderr.contains("no usable wgpu adapter") {
        note("SKIP: no usable wgpu adapter, restore proof not run");
        return;
    }
    assert_eq!(run.exit_code(), 0, "stderr: {}", run.stderr);

    let counts: Vec<u32> = run
        .stdout
        .lines()
        .filter_map(|line| {
            line.strip_prefix("rendered ")
                .and_then(|rest| rest.strip_suffix(" frames"))
                .and_then(|n| n.parse().ok())
        })
        .collect();
    assert_eq!(counts, vec![5], "stdout: {}", run.stdout);

    // The saved tab really was opened, off the UI thread, while the window rendered: the request
    // reached the server even though its answer never came.
    assert!(
        touched_rx.recv_timeout(Duration::from_secs(5)).is_ok(),
        "the saved tab was never opened; stderr: {}",
        run.stderr
    );

    assert!(
        began.elapsed() < OVERALL_DEADLINE,
        "the whole run finished within {OVERALL_DEADLINE:?}, took {:?}",
        began.elapsed()
    );
}

/// batch-6 T3: a real launch with no target reopens the saved session — the first page takes the start
/// page's place in the active tab and the second opens behind it — so the restore is not only
/// non-blocking but actually shows what it fetched.
#[test]
fn a_saved_session_reopens_its_tabs_after_the_window_exists() {
    let Some(mut compositor) = start_compositor() else {
        note(SKIP_LINE);
        return;
    };

    // Two pages whose titles name them, so the tab list on stderr says which tab is which.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        use std::io::Read as _;
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request);
            let head = String::from_utf8_lossy(&request).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let name = path.trim_start_matches('/');
            let body = format!("<!doctype html><title>{name}</title><p>{name}</p>");
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = socket.write_all(head.as_bytes());
            let _ = socket.write_all(body.as_bytes());
            let _ = socket.flush();
        }
    });

    let dir = runtime_dir("reopen");
    let _cleanup = DirGuard(dir.clone());
    let data = dir.join("data");
    std::fs::create_dir_all(data.join("meowrust")).expect("the data home");
    std::fs::write(
        data.join("meowrust/session"),
        format!("{base}/one\n{base}/two\n"),
    )
    .expect("the session file");
    let state = dir.join("state");
    std::fs::create_dir_all(&state).expect("the state home");

    let run = run_shell(
        &["--frames", "5"],
        &[
            ("XDG_RUNTIME_DIR", compositor.runtime_dir_str()),
            ("WAYLAND_DISPLAY", compositor.socket_name.as_str()),
            ("XDG_DATA_HOME", data.to_str().expect("UTF-8 data home")),
            ("XDG_STATE_HOME", state.to_str().expect("UTF-8 state home")),
        ],
        RUN_DEADLINE,
        &dir,
    );

    assert!(compositor.alive(), "weston died during the run");
    assert!(
        !run.timed_out(),
        "meow-shell did not exit; stderr: {}",
        run.stderr
    );
    if run.stderr.contains("no usable wgpu adapter") {
        note("SKIP: no usable wgpu adapter, restore proof not run");
        return;
    }
    assert_eq!(run.exit_code(), 0, "stderr: {}", run.stderr);
    // The tab list is printed when a tab opens: the first saved page is the active tab (it replaced the
    // start page) and the second opened behind it.
    assert!(
        run.stderr.contains("[1*] one") && run.stderr.contains("[2] two"),
        "the saved tabs did not reopen in order; stderr: {}",
        run.stderr
    );
}

/// c9941cf follow-up: a saved tab whose fetch fails keeps its URL in the session. An offline launch
/// used to drop it from `restoring.urls` before deciding it had failed, so the next save erased it.
#[test]
fn a_saved_tab_that_fails_to_load_keeps_its_url_in_the_session() {
    let Some(mut compositor) = start_compositor() else {
        note(SKIP_LINE);
        return;
    };

    // One page that loads, so a tab opens and the session is saved after the restore.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let good = format!("http://{}/good", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        use std::io::Read as _;
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request);
            let body = "<!doctype html><title>good</title>";
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = socket.write_all(head.as_bytes());
            let _ = socket.write_all(body.as_bytes());
            let _ = socket.flush();
        }
    });
    // A port nobody listens on: this tab's fetch fails while the other one succeeds.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let dead = format!("http://{}/dead", closed.local_addr().unwrap());
    drop(closed);

    let dir = runtime_dir("offline-restore");
    let _cleanup = DirGuard(dir.clone());
    let data = dir.join("data");
    std::fs::create_dir_all(data.join("meowrust")).expect("the data home");
    std::fs::write(data.join("meowrust/session"), format!("{dead}\n{good}\n"))
        .expect("the session file");
    let state = dir.join("state");
    std::fs::create_dir_all(&state).expect("the state home");

    let run = run_shell(
        &["--frames", "5"],
        &[
            ("XDG_RUNTIME_DIR", compositor.runtime_dir_str()),
            ("WAYLAND_DISPLAY", compositor.socket_name.as_str()),
            ("XDG_DATA_HOME", data.to_str().expect("UTF-8 data home")),
            ("XDG_STATE_HOME", state.to_str().expect("UTF-8 state home")),
        ],
        RUN_DEADLINE,
        &dir,
    );
    assert!(compositor.alive(), "weston died during the run");
    assert!(
        !run.timed_out(),
        "meow-shell did not exit; stderr: {}",
        run.stderr
    );
    if run.stderr.contains("no usable wgpu adapter") {
        note("SKIP: no usable wgpu adapter, offline restore proof not run");
        return;
    }
    assert_eq!(run.exit_code(), 0, "stderr: {}", run.stderr);

    let saved = std::fs::read_to_string(data.join("meowrust/session")).expect("the saved session");
    assert!(
        saved.lines().any(|line| line == dead),
        "the failed tab was erased from the session: {saved}"
    );
    assert!(
        saved.lines().any(|line| line == good),
        "the tab that loaded was erased from the session: {saved}"
    );
}

/// How long the held script keeps the server from answering. Longer than this laptop's window start-up
/// (the headless proof's first frame is 1.3-1.5 s), short enough that two runs fit the test's bounds.
const SCRIPT_HOLD: Duration = Duration::from_secs(3);

/// The one `first frame <ms> ms` line's number.
fn first_frame_ms(stdout: &str) -> Option<u64> {
    stdout.lines().find_map(|line| {
        line.strip_prefix("first frame ")?
            .strip_suffix(" ms")?
            .parse()
            .ok()
    })
}

/// F019 step 3: the window paints the parsed page before a load-time script's fetch completes. The
/// server answers the page at once and holds `/slow.js` for [`SCRIPT_HOLD`]; that script is the only
/// thing that sets the page's title. The same page runs twice, held and not held, so the window's own
/// start-up cost is subtracted out: the held run's first frame may not inherit the wait. The script
/// must still run after the frame — the history entry carries the title it set — which is what a
/// window that never ran it would lose.
#[test]
fn a_held_load_time_script_does_not_hold_the_first_frame() {
    let began = Instant::now();
    let Some(mut compositor) = start_compositor() else {
        note(SKIP_LINE);
        return;
    };

    // Bind first: the page's `<script src>` names the port.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let page_url = format!("{origin}/page.html");
    let held = Arc::new(AtomicBool::new(true));
    let hold = held.clone();
    std::thread::spawn(move || {
        use std::io::Read as _;
        let page = "<!doctype html><title>markup</title><body><p id=p>parsed</p>\
                    <script src=\"/slow.js\"></script></body>";
        let script = "document.title = 'scripted';";
        for stream in listener.incoming() {
            let Ok(mut socket) = stream else { continue };
            let mut request = [0u8; 4096];
            let read = socket.read(&mut request).unwrap_or(0);
            let head = String::from_utf8_lossy(&request[..read]).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let (kind, reply) = if path.ends_with(".js") {
                if hold.load(Ordering::Relaxed) {
                    std::thread::sleep(SCRIPT_HOLD);
                }
                ("text/javascript", script)
            } else {
                ("text/html", page)
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                reply.len()
            );
            let _ = socket.write_all(head.as_bytes());
            let _ = socket.flush();
        }
    });

    let dir = runtime_dir("first-paint");
    let _cleanup = DirGuard(dir.clone());
    let data = dir.join("data");
    let state = dir.join("state");
    fs::create_dir_all(&data).expect("the data home");
    fs::create_dir_all(&state).expect("the state home");
    let env = [
        ("XDG_RUNTIME_DIR", compositor.runtime_dir_str()),
        ("WAYLAND_DISPLAY", compositor.socket_name.as_str()),
        ("XDG_DATA_HOME", data.to_str().expect("UTF-8 data home")),
        ("XDG_STATE_HOME", state.to_str().expect("UTF-8 state home")),
    ];

    let held_run = run_shell(&["--frames", "2", &page_url], &env, RUN_DEADLINE, &dir);
    // The server is shared by both runs; only the script's answer changes.
    held.store(false, Ordering::Relaxed);
    let fast_run = run_shell(&["--frames", "2", &page_url], &env, RUN_DEADLINE, &dir);

    assert!(compositor.alive(), "weston died during the runs");
    for run in [&held_run, &fast_run] {
        assert!(
            !run.timed_out(),
            "meow-shell did not exit within {RUN_DEADLINE:?}; stderr: {}",
            run.stderr
        );
        if run.stderr.contains("no usable wgpu adapter") {
            note("SKIP: no usable wgpu adapter, first-paint proof not run");
            return;
        }
        assert_eq!(run.exit_code(), 0, "stderr: {}", run.stderr);
    }

    let slow = first_frame_ms(&held_run.stdout).unwrap_or_else(|| {
        panic!(
            "no `first frame` line in the held run's stdout: {}",
            held_run.stdout
        )
    });
    let fast = first_frame_ms(&fast_run.stdout).unwrap_or_else(|| {
        panic!(
            "no `first frame` line in the fast run's stdout: {}",
            fast_run.stdout
        )
    });
    assert!(
        slow < fast + SCRIPT_HOLD.as_millis() as u64 / 2,
        "the first frame waited for the held script: {slow} ms held against {fast} ms not held \
         (hold {} ms)",
        SCRIPT_HOLD.as_millis()
    );

    let history = std::fs::read_to_string(data.join("meowrust/history.tsv")).expect("history");
    assert!(
        history
            .lines()
            .any(|line| line.starts_with(&page_url) && line.split('\t').nth(1) == Some("scripted")),
        "the script never ran after the first frame; history: {history}"
    );

    assert!(
        began.elapsed() < OVERALL_DEADLINE,
        "two runs must fit {OVERALL_DEADLINE:?}, took {:?}",
        began.elapsed()
    );
}
