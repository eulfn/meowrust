//! `meow-shell <target> [--frames N]`: open a Blitz window, load one page through `meow-net`, then
//! either render N frames and exit 0, or run until the window is closed.
//!
//! Exit codes follow `meow`: 0 ok, 1 the target is unreadable or the window fails, 2 usage.

use std::future::Future;
use std::pin::pin;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant};

use anyrender_vello::{VelloWindowRenderer, wgpu};
use blitz_dom::Document;
use blitz_shell::{BlitzApplication, BlitzShellEvent, BlitzShellProxy, WindowConfig};
use blitz_traits::shell::ColorScheme;
use meow_shell::chrome::{
    AddressDropdown, AddressField, AddressSelection, ChromeRenderer, RowPress, StripAction,
    StripButton, TabDrag, TabStrip, address_caret_at, address_row, chrome_inset, row_press,
    strip_action,
};
use meow_shell::crash;
use meow_shell::exit::WindowExit;
use meow_shell::find::{find_after, select_match};
use meow_shell::interact::{
    Activation, LinkNav, activate, focus_step, hovered_link, hovered_new_tab_link, page_wants_keys,
    scroll_for_key, scroll_to_fragment, select_all_text,
};
use meow_shell::loading::{self, Loading};
use meow_shell::nav::{
    Action, CertPage, Download, Fetched, Navigator, Next, Page, Tabs, UrlEntry, certificate_click,
    fetch_page, key_action, mouse_action,
};
use meow_shell::page::{FilePrompt, PageDoc, unload_document};
use meow_shell::scheme;
use meow_shell::screenshot;
use meow_shell::session::Session;
use meow_shell::store::{
    BOOKMARKS_URL, Entry as StoreEntry, HELP_URL, HISTORY_URL, START_URL, Store,
};
use meow_shell::{
    EarlyRedraw, build_document, build_page_with_referrer_unscripted, page_label, page_refresh,
};
use url::Url;
use winit::application::ApplicationHandler;
use winit::data_transfer::{DataTransferSendBuilder, TypeHint};
use winit::event::{ButtonSource, ElementState, MouseButton, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, AsyncRequestSerial, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::WindowId;

const USAGE: &str = "usage: meow-shell [<target>] [--frames N [--input-probe]]";

/// Blitz's style/layout recursion overflows the 8 MiB main-thread stack on deeply nested pages
/// (KNOWN_ISSUES: deep nesting). The whole window path — document build, JS, style, layout and the
/// resolves the event loop triggers — runs on a worker with a 256 MiB stack instead.
const STACK: usize = 256 << 20;

/// How long a transient status (Ctrl+Shift+S's path or failure, Ctrl+Shift+D's scheme) stays in the
/// title before the tab's own title returns.
const TITLE_HOLD: Duration = Duration::from_secs(3);

/// The window's renderer: the GPU one, with the shell's tab strip and loading bar painted over the page.
type WindowRend = ChromeRenderer<VelloWindowRenderer>;

/// How often the loading bar is repainted while it moves; it eases, so this is smooth enough.
const BAR_FRAME: Duration = Duration::from_millis(50);

/// `main` is a thin launcher so every Blitz call runs on [`STACK`]. Keeping the event loop on that
/// worker also covers the first paint and every later resolve, not just the initial document build.
fn main() -> ExitCode {
    // Time to first paint is what a person feels, so the clock starts here, before the window thread
    // exists: `--frames N` reports this offset rather than the whole run's wall time.
    let started = Instant::now();
    #[cfg(target_os = "linux")]
    {
        if let Some(select) = meow_shell::gpu::driver_choice() {
            // SAFETY: the process has one thread here, so nothing reads the environment meanwhile.
            unsafe {
                std::env::set_var(meow_shell::gpu::SELECT, select);
                std::env::set_var(meow_shell::gpu::BACKEND, "vulkan");
            }
            meow_shell::gpu::NARROWED.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        // SAFETY: a plain setting of the C allocator, before any thread uses it. Each thread that
        // allocates otherwise gets a 64 MiB arena of its own, whose free pages the others cannot use.
        #[cfg(target_env = "gnu")]
        unsafe {
            libc::mallopt(libc::M_ARENA_MAX, 2);
        }
        // winit refuses an event loop off the main thread unless the backend opts in (R28 still
        // handles a compositor that cannot start: `build_event_loop` returns an error, not a panic).
        let worker = std::thread::Builder::new()
            .name("meow-shell".to_owned())
            .stack_size(STACK)
            .spawn(move || run(started));
        match worker {
            Ok(handle) => handle.join().unwrap_or(ExitCode::FAILURE),
            Err(error) => {
                eprintln!("meow-shell: cannot start the window thread: {error}");
                ExitCode::FAILURE
            }
        }
    }
    // Other platforms have no with_any_thread guarantee, so keep their event loop on the main
    // thread; the large-stack worker is a Linux fix for the stack depth we measured here.
    #[cfg(not(target_os = "linux"))]
    {
        run(started)
    }
}

fn run(started: Instant) -> ExitCode {
    // The hook remains a backstop for dependency panics, including adapter selection.
    // Frame and event-loop errors return through WindowExit.
    std::panic::set_hook(Box::new(|info| {
        let payload = info.payload();
        let message = payload
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
            .unwrap_or("panicked");
        // P2-9: a screenshot's render panics when there is no graphics device; `screenshot::png`
        // catches it and shows the failure in the title, so this panic must not end the browser.
        if meow_shell::screenshot::contained() {
            eprintln!("meow-shell: screenshot render panicked: {message}");
            return;
        }
        // The location makes a field report actionable; on a payload-only panic it is absent.
        let location = info.location();
        match location {
            Some(location) => eprintln!("meow-shell: {message} at {location}"),
            None => eprintln!("meow-shell: {message}"),
        }
        // D54: the same panic leaves a report with the backtrace and every tab's URL, and its path is
        // printed so a bug report can carry it. `record` never panics (see `crash`), and a report
        // that could not be written must not change what this hook does: exit 1 either way.
        let location_text = location.map(ToString::to_string);
        match crash::record(message, location_text.as_deref()) {
            Some(path) => eprintln!("meow-shell: crash report {}", path.display()),
            None => eprintln!("meow-shell: could not write a crash report"),
        }
        // Not `process::exit`: its handlers take down the drivers that another thread may be starting.
        // SAFETY: it ends the process at once, and after a crash nothing is left to put away.
        unsafe { libc::_exit(1) }
    }));

    let args: Vec<String> = std::env::args().skip(1).collect();
    // `--input-probe` (Real input reaches the page through winit) rides on a `--frames` run: it is
    // taken out before the usual arguments are read, and is a usage error without `--frames`.
    let input_probe = args.iter().any(|arg| arg == "--input-probe");
    let args: Vec<String> = args
        .into_iter()
        .filter(|arg| arg != "--input-probe")
        .collect();
    let Some((target, frames)) = parse_args(&args) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if input_probe && frames.is_none() {
        eprintln!("meow-shell: --input-probe needs --frames N");
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    // The graphics stack takes a few hundred milliseconds to start and the page's server about as long
    // to answer, and neither needs the other: start it now (A launch does its waiting at once).
    let graphics = std::thread::spawn(start_graphics);
    // D99: the settings file is read once, before anything parses an address.
    let settings = meow_shell::settings::load();
    let scheme_ahead = settings
        .dark
        .is_none()
        .then(|| std::thread::spawn(scheme::detect));
    if let Some(url) = settings.search.clone() {
        meow_nav::set_search_url(url);
    }

    // With no target the start page is generated in process — `meow://start` is never fetched — and
    // nothing is fetched before the window exists (batch-6 T3). A target the user gave still goes
    // through `meow-net` before any window exists (R29/D15), so an unreadable target is an error
    // naming it and no window is ever opened.
    let store = Store::new();
    let mut session = Session::new();
    // F6: one instance owns the session. A second one runs read-only and starts clean: it neither reads
    // the owner's tabs nor writes over them. The guard lives to the end of `main`.
    let session_lock = session.try_own();
    let owner = session_lock.is_some();
    // batch-6 T3: a crash report newer than the session means the last run died, most likely on one of
    // the tabs it saved; reopening them would do it again. Drop the session — the report lists the tabs
    // — so this launch starts clean and the next one is not held back either.
    let crash_newer = owner && session.after_crash();
    let unclean = owner && !crash_newer && session.was_unclean();
    if crash_newer {
        eprintln!(
            "meow-shell: the previous run crashed; not reopening its tabs (kept in session.unclean)"
        );
        session.set_aside();
    } else if unclean {
        // F1: a signal or an OOM kill leaves no report, only the marker the run never removed.
        eprintln!("meow-shell: the previous run did not exit cleanly; not reopening its tabs");
        session.set_aside();
    }
    // batch-6 T3: a launch with no target reopens the last run's tabs, but only once the window exists:
    // they wait here and are fetched one at a time off the UI thread. Until this, up to 16 sequential
    // fetches — each with the full connect and read timeouts — ran before any window opened.
    // F6: a launch with a target restores them too, behind the target's tab, so saving never replaces
    // the saved session with one tab.
    let restore = session.launch_restore(owner, crash_newer, unclean);
    // R29: a target the user gave is fetched through `meow-net` before any window exists, so an
    // unreadable one is an error naming it and no window is ever opened. A certificate failure is not
    // unreadable: `startup_page` builds the same interstitial a typed address gets, so the run renders
    // it and "Continue anyway" accepts the certificate the page shows.
    // Saved cookies outlive the run: loaded before the target's request, so it already carries a saved
    // login, and written back as they change. Only the session's owner keeps them: a second, read-only
    // instance runs on an in-memory jar and never writes over the owner's file (F6).
    if owner {
        meow_shell::store::use_profile_cookies();
        meow_shell::store::use_profile_cache();
    }
    let (target, page) = match target {
        None => (
            START_URL.to_owned(),
            Page::generated(START_URL, store.start_page()),
        ),
        Some(target) => match meow_shell::nav::startup_page(&target) {
            Ok(page) => (page.target.clone(), page),
            Err(error) => {
                eprintln!("meow-shell: {error}");
                // A driver still starting on its thread must not meet the process's exit handlers.
                let _ = graphics.join();
                return ExitCode::from(1);
            }
        },
    };

    // The history entry the window starts with, kept as Alt+Home's target. Built here rather than
    // further down because the crash report wants the tab's URL before anything can panic (D54):
    // `Shell::refresh_title` replaces this one-tab snapshot on every later tab or navigation change.
    // Only a page the user asked for becomes a history entry: the start page is generated locally, so
    // nothing tries to load `meow://start` again — which is why it is named from `target` instead.
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut navigator = Navigator::new(cwd.clone());
    // The startup target was fetched before this navigator existed: its policy belongs to the page
    // on screen, so the first link from it follows what the response named.
    navigator.set_referrer_policy(page.referrer_policy);
    if target != START_URL {
        navigator.start(&target);
    }
    if let Some(url) = settings.home.clone() {
        navigator.set_home(url);
    }
    let first_url = navigator
        .current()
        .map_or_else(|| target.clone(), ToString::to_string);
    crash::remember(&[crash::tab_line(1, true, &first_url)]);

    // A test-only trigger (`tests/crash_report.rs`), compiled into debug builds only (N3): it panics
    // after the hook is installed and the first URL is recorded, and before the adapter probe, so the
    // crash-report path runs in a real child process on a machine with no GPU and no compositor. Nothing
    // sets it in a normal run, and a release binary has no environment variable that kills the window.
    #[cfg(debug_assertions)]
    if let Ok(message) = std::env::var("MEOW_SHELL_PANIC") {
        panic!("{message}");
    }

    // R28: a machine with no adapter must fail here, before the event loop is built and before a
    // window exists, not inside the renderer's `expect("Error creating DeviceHandle")`. The probe
    // runs first because building the loop fails without a compositor, which would otherwise mask
    // the missing adapter on a headless machine. Its `AdapterInfo` is kept so the run can report
    // which adapter the probe selected (R30).
    let (renderer, adapter) = match graphics
        .join()
        .unwrap_or_else(|_| Err("no graphics".into()))
    {
        Ok(started) => started,
        Err(error) => {
            // The one driver this launch chose may be the one that does not work: start again with
            // them all. Returns only when that is not what happened, or the restart itself failed.
            meow_shell::gpu::restart_with_every_driver();
            eprintln!("meow-shell: {error}");
            return ExitCode::from(1);
        }
    };

    // R28: build the loop here instead of `blitz_shell::create_default_event_loop`, whose
    // `EventLoop::builder().build().unwrap()` panics when there is no compositor. It sets
    // `ControlFlow::Wait`, so this does too.
    let event_loop = match build_event_loop() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            eprintln!("meow-shell: {error}");
            return ExitCode::from(1);
        }
    };
    event_loop.set_control_flow(ControlFlow::Wait);

    let (proxy, receiver) = BlitzShellProxy::new(event_loop.create_proxy());
    let clock = Arc::new(FrameClock::new(started));
    // R32: built after the loop so sub-resource arrivals have an event loop to wake.
    let early = EarlyRedraw::new(proxy.clone());
    // S1: the profile's storage directory, before any document is built — a page's scripts write
    // `localStorage` while it is parsed, and with no absolute data home storage is a no-op rather than
    // a write under the working directory.
    meow_shell::store::use_profile_storage();
    // `document.cookie` reads and writes the jar the page's requests use; the same before-any-document
    // rule, since a page's scripts read cookies while it is parsed.
    meow_shell::store::use_cookie_jar();
    // The first tab's `window.name` cell: the document built here gets it, and `Tabs` keeps it, so a
    // load-time write and every later navigation in tab 1 share one name.
    let window_name = meow_shell::new_window_name();
    let mut doc = build_page_with_referrer_unscripted(
        &page.html,
        &page.target,
        Some(early.clone()),
        page.script_policy.as_ref(),
        // F019: the startup page is built with its scripts due — the window paints it first and runs
        // them on the first turn — so it is the unscripted build that the window's paths all use.
        None,
        window_name.clone(),
        page.charset,
        Some(&page.content_type),
        page.last_modified.as_deref(),
    );
    early.bind(doc.id());
    let links = LinkNav::new({
        let proxy = proxy.clone();
        move || proxy.wake_up()
    });
    doc.set_navigation_provider(Arc::new(links.clone()));
    // A navigation a load-time script asked for waited in the page for this queue: play it now.
    doc.deliver_pending_navigation(&links);
    // The startup document's certificate page, when the target was refused: "Continue anyway" on it
    // accepts the certificate the page shows, exactly as `make_doc` does for every later page.
    doc.set_certificate_page(page.certificate.clone());
    let label = page_label(&doc, &target);
    // The first page is a top-level navigation too; it is not a generated internal page. A failed
    // page is not a visit, as on the typed path: the refused address did not load. F019: the record
    // is written once the label is final — after the scripts this build left due have run on the
    // window's first turn (`Shell::record_pending_visit`) — so history keeps the title a script set.
    let startup_visit = navigator
        .current()
        .filter(|_| !page.failed)
        .map(ToString::to_string);
    let first_refresh = page
        .refresh
        .or_else(|| page_refresh(&doc, &target))
        .filter(|r| r.url.as_str() != target)
        .map(|r| (std::time::Instant::now() + r.delay, r.url));
    let mut tabs: Tabs<Box<dyn Document>> = Tabs::new_named(navigator, label, window_name);
    // D129: a tab that stops being active is never ticked — the refill loop below runs only the
    // document swapped into the view — so a busy loop in a background tab does not run at all. The
    // callback still tells the engine its page is hidden (the doc in the view is handled by `swap`).
    tabs.set_visibility_callback(|doc, visible| {
        let page = (&mut **doc as &mut dyn std::any::Any).downcast_mut::<PageDoc>();
        if let Some(page) = page {
            page.set_visible(visible);
        }
    });
    if let Some(zoom) = settings.zoom {
        tabs.set_base_zoom(zoom);
    }
    let scheme = match settings.dark {
        Some(true) => ColorScheme::Dark,
        Some(false) => ColorScheme::Light,
        None => scheme_ahead
            .and_then(|ahead| ahead.join().ok())
            .unwrap_or(ColorScheme::Light),
    };
    // D90: a page's `matchMedia('(prefers-color-scheme: …)')` answers from the scheme the window
    // renders with, so the two cannot disagree.
    meow_js::set_prefers_dark(scheme == ColorScheme::Dark);
    let mut application = Shell::new(
        proxy,
        receiver,
        frames,
        Arc::clone(&clock),
        tabs,
        links,
        scheme,
    );
    // F019: the startup page's visit, recorded once its due scripts have run.
    if let Some(url) = startup_visit {
        application.tabs.owe_visit(url, false);
    }
    application.refresh = first_refresh;
    application.input_probe = input_probe;
    application.session = session.clone();
    application.add_window(WindowConfig::new(
        Box::new(doc),
        ChromeRenderer::new(renderer),
    ));
    // batch-6 T3: only now do the saved tabs start loading, on a worker of their own, so no server's
    // wait can hold up the window. The launch's warning, if any, rides in the title (F1/V7): the tabs
    // that were not reopened are why the window is emptier than the last run left it.
    if restore.warn {
        application.restore_warning = Some(if crash_newer {
            "the last run crashed; its tabs were not reopened"
        } else {
            "the last run did not exit cleanly; its tabs were not reopened"
        });
    }
    application.start_restore(restore.tabs);

    // F1: from here until the loop ends, a signal that kills the process leaves this marker behind.
    session.mark_running();
    let ran = event_loop.run_app(Box::new(application));
    session.mark_clean();
    drop(session_lock);
    let status = clock.exit.finish(ran.map_err(|error| error.to_string()));
    if status != ExitCode::SUCCESS {
        return status;
    }

    let rendered_count = clock.frames.load(Ordering::Relaxed);
    if frames.is_some() {
        // What a person feels: the first paint, printed before the count and only when a frame was
        // painted (a run that reached none has nothing to report).
        let first = clock.first_ms.load(Ordering::Relaxed);
        if first > 0 {
            println!("first frame {first} ms");
        }
        // What the whole run cost the network: response body bytes, requests that went out, and the
        // answers the HTTP cache gave without one. `--frames` only, so an interactive run's terminal
        // stays as it was.
        let net = meow_net::net_stats();
        println!(
            "net {} bytes {} requests {} cache hits",
            net.bytes, net.requests, net.cache_hits
        );
        println!("rendered {rendered_count} frames");
    }
    // R30: name the adapter the probe selected, after the frame count, so the headless proof can
    // tell the laptop's Intel GPU from a software device (`DeviceType::Cpu`, e.g. llvmpipe). The
    // probe proves one is reachable; this reports which. The renderer selects again with a surface
    // (`Some(&surface)`) and the two agree in practice, but the adapter reported here is the probe's.
    println!(
        "adapter: {} {:?} {:?}",
        adapter.name, adapter.backend, adapter.device_type
    );

    // finding 4/T35: with `--frames N`, a loop that ends before N frames were rendered is a
    // failure, not a success. It ends early when the compositor closes the window (blitz-shell
    // removes the window and calls `exit()`, `application.rs:231-239`), which `run_app` reports as
    // `Ok`. Without `--frames` this never fires.
    if let Some(message) = frames_shortfall(frames, rendered_count) {
        eprintln!("{message}");
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

/// finding 4: the `meow-shell: rendered <k> of <n> frames` line when a `--frames N` run ended
/// before N frames were rendered, or `None` when it reached its target or had no limit.
fn frames_shortfall(target: Option<u32>, rendered: usize) -> Option<String> {
    let target = target?;
    (rendered < target as usize)
        .then(|| format!("meow-shell: rendered {rendered} of {target} frames"))
}

/// `<target>` and an optional `--frames N` (N >= 1), in any order. A missing target is `None` inside
/// the tuple — the start page, not an error; the whole thing is `None` for a usage error: an unknown
/// flag, a missing or non-numeric frame count, or more than one target.
fn parse_args(args: &[String]) -> Option<(Option<String>, Option<u32>)> {
    let mut target = None;
    let mut frames = None;
    let mut rest = args.iter();

    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--frames" if frames.is_none() => {
                let n: u32 = rest.next()?.parse().ok()?;
                if n == 0 {
                    return None;
                }
                frames = Some(n);
            }
            _ if arg.starts_with('-') => return None,
            _ if target.is_none() => target = Some(arg.clone()),
            _ => return None,
        }
    }

    Some((target, frames))
}

/// Build the event loop for the large-stack worker. Linux/winit requires `with_any_thread` when
/// the loop is not created on the process's main thread; both backend traits set the same flag.
fn build_event_loop() -> Result<EventLoop, String> {
    let mut builder = EventLoop::builder();
    #[cfg(target_os = "linux")]
    {
        winit::platform::wayland::EventLoopBuilderExtWayland::with_any_thread(&mut builder, true);
        winit::platform::x11::EventLoopBuilderExtX11::with_any_thread(&mut builder, true);
    }
    builder.build().map_err(|error| error.to_string())
}

/// The window's renderer with its device and shaders on their way, and the adapter it will draw with
/// (A launch does its waiting at once). One graphics instance serves the probe and the renderer.
fn start_graphics() -> Result<(VelloWindowRenderer, wgpu::AdapterInfo), String> {
    let mut renderer = VelloWindowRenderer::new();
    let adapter = check_adapter(renderer.instance())?;
    renderer.warm_up();
    Ok((renderer, adapter))
}

/// Prove a wgpu adapter is reachable without a window, so R28's no-adapter case is an error we
/// name rather than a panic in the renderer, and hand back its `AdapterInfo` so the run can report
/// which adapter the probe selected (R30). `anyrender_vello` re-exports wgpu, so this costs no
/// dependency of our own (R27).
///
/// It selects through `initialize_adapter_from_env_or_default` — the exact call the renderer makes
/// (`wgpu_context::DeviceHandle::new_from_compatible_surface`), so probe and renderer agree on the
/// adapter and the probe cannot pass while the renderer panics. There is no surface before the
/// window, so the probe passes `None`; the name/backend rules (`WGPU_ADAPTER_NAME`/`WGPU_BACKEND`)
/// are the same either way. The trade: that call panics when `WGPU_ADAPTER_NAME` matches nothing,
/// so the probe is itself a panic site — `main`'s hook turns it into exit 1 (R28).
fn check_adapter(instance: &wgpu::Instance) -> Result<wgpu::AdapterInfo, String> {
    block_on(wgpu::util::initialize_adapter_from_env_or_default(
        instance, None,
    ))
    .map(|adapter| adapter.get_info())
    .map_err(|error| format!("no usable wgpu adapter: {error}"))
}

/// `request_adapter` is async and this crate takes no runtime dependency, so park the thread and
/// let the future's own waker unpark it.
fn block_on<F: Future>(future: F) -> F::Output {
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }

    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = pin!(future);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::park(),
        }
    }
}

/// Which of the shell's two typed entries is open (N5). At most one, by construction: the old
/// `editing` / `finding` / `find_status` fields could all be set at once, and every action had to
/// re-decide the mode by checking `finding` first, so a new action that forgot typed into the wrong
/// bar.
#[derive(Debug)]
enum Entry {
    /// No entry: the keys are the page's.
    None,
    /// The address bar (Ctrl+L), shown in the window title; Enter loads its text.
    Address(UrlEntry),
    /// The find prompt (Ctrl+F). Enter keeps this mode so Enter cycles matches; `status` replaces the
    /// prompt with `find: text (n/m)` once a search has run.
    Find {
        query: UrlEntry,
        status: Option<String>,
    },
    /// A path for a file input, typed here when no file chooser can answer (A file input asks the
    /// user for its files). `doc` is the document the input belongs to, so a path typed after a
    /// navigation never reaches another page's input; with `multiple`, `;` separates paths.
    File {
        prompt: FilePrompt,
        doc: usize,
        path: UrlEntry,
    },
}

/// The title the window shows for whichever entry is open, from the entry, the tab's label and the
/// find prompt: an address bar shows its own line — the seeded URL, the text being typed, or the
/// completion — so a page whose due scripts run before the first keystroke cannot put the tab's
/// "Start" over it. `refresh_title` and `paste_into_entry` ask this one place instead of keeping a
/// copy of the choice each.
fn entry_title(entry: &Entry, tab: &str, find: &str) -> String {
    match entry {
        Entry::Address(entry) => entry.title(),
        Entry::Find { .. } => find.to_owned(),
        Entry::File { prompt, path, .. } => {
            let what = if prompt.multiple {
                "files (; between paths)"
            } else {
                "a file"
            };
            format!(
                "Choose {what}: {}  (Enter attaches, Esc leaves)",
                path.shown()
            )
        }
        Entry::None => tab.to_owned(),
    }
}

/// What the bookmark keys flash in the title for `TITLE_HOLD`: the state the page is in after the
/// key, so Ctrl+D and Ctrl+Shift+B answer in the same words.
fn bookmark_flash(bookmarked: bool) -> &'static str {
    if bookmarked {
        "Bookmarked"
    } else {
        "Bookmark removed"
    }
}

/// Ctrl+Shift+B again on a page it just unbookmarked: put the record the undo slot holds back,
/// clearing the slot only when `Store::restore` lands. A refused restore (a full file, or a rewrite
/// that fails) keeps the record, so the key can try again once a bookmark is freed, and the flash
/// never claims a restore that did not happen.
fn undo_removed(
    store: &Store,
    removed: &mut Option<(String, StoreEntry)>,
    url: &str,
) -> &'static str {
    let Some((page, entry)) = removed.as_ref() else {
        return "No bookmark removed";
    };
    if page.as_str() != url {
        return "No bookmark removed";
    }
    if store.restore(entry.clone()) {
        *removed = None;
        "Bookmark restored"
    } else {
        "Cannot restore bookmark"
    }
}

impl Entry {
    /// Ctrl+L: the address bar in front of `current`, whatever was open before.
    fn address(current: Option<String>) -> Self {
        Entry::Address(UrlEntry::seed(current.unwrap_or_default()))
    }

    /// Ctrl+F: an empty find prompt, whatever was open before.
    fn find() -> Self {
        Entry::Find {
            query: UrlEntry::seed(String::new()),
            status: None,
        }
    }

    /// Is any entry open? Its keys are ours then, and the Ime must not reach the page.
    fn is_open(&self) -> bool {
        !matches!(self, Entry::None)
    }

    /// A find status line is stale once its query changes.
    fn edit(&mut self, edit: impl FnOnce(&mut UrlEntry)) {
        match self {
            Entry::Address(entry) => edit(entry),
            Entry::Find { query, status } => {
                edit(query);
                *status = None;
            }
            Entry::File { path, .. } => edit(path),
            Entry::None => {}
        }
    }

    /// Close the find bar and keep an open address bar as it was: a navigation or a new tab keeps the
    /// address the user is typing.
    fn drop_find(&mut self) {
        if matches!(self, Entry::Find { .. }) {
            *self = Entry::None;
        }
    }
}

/// The automatic-refresh chain a tab has followed: each URL an automatic refresh was followed to,
/// oldest first. Two pages that refresh to each other (A to B to A, by `<meta http-equiv=refresh>` or
/// an HTTP `Refresh` header) form a loop at the refresh delay; [`follow`](Self::follow) refuses the
/// instruction that would close a loop at a very short wait, and [`reset`](Self::reset) starts a new
/// chain for a navigation the user made.
#[derive(Default)]
struct RefreshChain(std::collections::VecDeque<String>);

impl RefreshChain {
    /// A wait at most this long that closes the chain is a ping-pong, not the page's own slow
    /// rotation: A to B and back again would fetch forever, one round per delay, with no user there
    /// to stop it.
    const SHORT: Duration = Duration::from_secs(1);
    /// How many hops the chain remembers. A run of more distinct pages is not a loop this catches;
    /// the bound only keeps the check (and its memory) finite.
    const MAX: usize = 16;

    /// Whether an automatic refresh to `url` after `delay` may be followed, recording the hop when it
    /// may. A revisit at a very short wait is refused.
    fn follow(&mut self, url: &str, delay: Duration) -> bool {
        if delay <= Self::SHORT && self.0.iter().any(|seen| seen == url) {
            return false;
        }
        if self.0.len() == Self::MAX {
            self.0.pop_front();
        }
        self.0.push_back(url.to_owned());
        true
    }

    /// A navigation the user made starts a new chain: coming back to a URL is not a loop then.
    fn reset(&mut self) {
        self.0.clear();
    }
}

/// The frame bookkeeping a `--frames N` run reports: how many frames have been painted, and the time
/// to the first one in whole ms (0 until that frame is counted). `main` starts it at the process
/// start and reads it after the loop; a page has no say in either number.
struct FrameClock {
    exit: WindowExit,
    started: Instant,
    frames: AtomicUsize,
    first_ms: AtomicU64,
}

impl FrameClock {
    fn new(started: Instant) -> Self {
        Self {
            started,
            exit: WindowExit::default(),
            frames: AtomicUsize::new(0),
            first_ms: AtomicU64::new(0),
        }
    }
}

/// Wraps `BlitzApplication` to count frames and stop the loop once `--frames N` is reached.
///
/// "N frames" means N redraws: blitz-shell 0.3.0-beta.7 emits no post-frame callback, so the
/// embedder counts the only event it can see, `WindowEvent::RedrawRequested`. The first paint is
/// counted too: `View::resume` requests a redraw while the renderer is `Pending`, and that
/// `RedrawRequested` enters `View::redraw`, which calls `complete_resume` and paints the frame.
struct Shell {
    inner: BlitzApplication<WindowRend>,
    clock: Arc<FrameClock>,
    target: Option<u32>,
    proxy: BlitzShellProxy,
    tabs: Tabs<Box<dyn Document>>,
    /// The typed entry that is open, at most one (N5): the address bar (Ctrl+L) or the find prompt
    /// (Ctrl+F). `Entry::None` when the keys belong to the page.
    entry: Entry,
    dropdown: AddressDropdown,
    address_selection: AddressSelection,
    mods: ModifiersState,
    links: LinkNav,
    /// Bookmarks and visit logs under $XDG_DATA_HOME/meowrust.
    store: Store,
    /// Ctrl+Shift+B's undo slot: the page URL the last removal this run was made from, and the record
    /// it took, so a second press on that same page puts it back with its own time. A removal the
    /// rewrite could not make fills nothing, a later removal that succeeds replaces what the slot
    /// holds, and Ctrl+D clears it.
    removed: Option<(String, StoreEntry)>,
    /// The open tabs' URLs, kept current so a restart or a crash reopens them (T3).
    session: Session,
    /// A navigation fetching on its own thread (D94); the window stays responsive while it runs.
    pending: Option<Pending>,
    /// The saved session's tabs, being fetched on a worker after the window opened (batch-6 T3).
    restoring: Option<Restoring>,
    /// The launch's warning in the title: the last run died and its tabs stayed closed
    /// ([`Session::launch_restore`]). `None` on a clean launch.
    restore_warning: Option<&'static str>,
    /// A Ctrl/middle click, or a click on a `target=_blank` link, opened a background tab; its button
    /// release must not reach the page.
    swallow_release: bool,
    tab_drag: Option<TabDrag>,
    dismissed_button: Option<MouseButton>,
    /// Ctrl+V or Shift+Insert in the address bar or find asked for the clipboard; `window_event` sends
    /// the request, since only it holds the event loop.
    paste_wanted: bool,
    /// Text Ctrl+C or Ctrl+X took from the address bar or find, for `window_event` to put on the
    /// clipboard: it holds the event loop the write needs.
    copy_wanted: Option<String>,
    /// The needle the last find Enter ran and the match it moved to (zero-based), so the next Enter
    /// steps on from that match. It counts only while the find prompt still shows that search's
    /// status: an edit to the query, or a new Ctrl+F, clears the status and so starts over.
    find_at: Option<(String, usize)>,
    /// The clipboard read in flight for that paste: its reply is the entry's, never the page's.
    paste_serial: Option<AsyncRequestSerial>,
    /// Keys whose press we handled; their release must not reach the page either.
    held_ours: std::collections::HashSet<KeyCode>,
    titled: bool,
    /// When the moving loading bar is next repainted; `None` while nothing loads.
    bar_next: Option<Instant>,
    /// A `<meta http-equiv="refresh">` of the page in the window: when to follow it and where. Any
    /// later page swap replaces or clears it, so a tab switch or a navigation cancels it.
    refresh: Option<(std::time::Instant, meow_nav::Url)>,
    /// The automatic-refresh chain the active tab has followed: an automatic refresh that comes back
    /// to a URL it already refreshed to, at a very short wait, is a ping-pong and is dropped.
    refresh_chain: RefreshChain,
    /// Set when the load in flight is an automatic refresh's, consumed by the next [`Shell::show`] so
    /// it knows whether this landing starts a new chain or extends one.
    refresh_landing: bool,
    /// The instant a transient status (Ctrl+Shift+S, Ctrl+Shift+D) leaves the title: the tab's own
    /// title returns then (`title_until`).
    title_until: Option<Instant>,
    /// Ctrl+W on the last tab: `window_event` closes the window.
    quit: bool,
    /// `--input-probe`: after the second frame, feed the window a pointer move, a wheel turn and keys
    /// through `window_event`, and print what the page made of them after the third.
    input_probe: bool,
    /// A `--frames N` run painted its last frame while the page's scripts were still owed (their
    /// bytes arrive off this thread): the run ends once they have run, without more frames
    /// counted, so N stays the frames painted and the scripts' work (its history visit) is not lost.
    exit_owed: bool,
    /// The colour scheme this run shows (D67): detected from the desktop at startup, flipped by
    /// Ctrl+Shift+D, written onto every document's viewport so `prefers-color-scheme` follows it.
    scheme: ColorScheme,
    /// Set by Enter in the address entry (T4) for the one `apply_next` that follows it, which moves the mark
    /// into the load it starts (`Pending::typed`) or the page it shows. It is never left set between events.
    typed: bool,
    /// The scroll offset a landed back/forward/reload must restore (D143), applied on the first redraw
    /// after the new document is laid out and then cleared. `None` otherwise.
    pending_scroll: Option<f64>,
    /// Fetch threads a page abandoned that have not returned yet (F4): the cap is read from here.
    abandoned: loading::Abandoned,
    /// Whether the cap's one line has been printed for this episode; cleared once a slot comes back.
    cap_noted: bool,
}

/// One navigation in flight (D94): the load's worker, and — for a Ctrl/middle-clicked link — the new
/// tab's navigator, which is added to the window only when the page lands.
struct Pending {
    loading: Loading,
    /// `None` for the window's active tab; `Some(nav)` for a tab opened in the background.
    new_tab: Option<Navigator>,
    /// The load answers an address the user typed (T4, U1): its landing is recorded as typed, and a page's
    /// own navigation cannot supersede it. It is dropped with the load, so Esc or a newer load clears it.
    typed: bool,
    /// When the load started: the loading bar's clock.
    started: Instant,
}

/// A page's own navigation (a meta refresh, a script) is not allowed to cancel a load the user typed (U1).
fn page_may_navigate(typed_load_pending: bool) -> bool {
    !typed_load_pending
}

/// The help page as a [`Page`] (D108), generated in process.
fn help_page_for_window() -> Page {
    Page::generated(HELP_URL, meow_shell::help::help_page())
}

/// The saved session's tabs, fetched on a worker after the window opened (batch-6 T3). Each page is
/// handed back through `rx`; `urls` is what has not been shown yet, so a session saved while this runs
/// still names them.
struct Restoring {
    rx: Receiver<(String, Result<Fetched, String>)>,
    urls: Vec<String>,
}

impl Shell {
    fn new(
        proxy: BlitzShellProxy,
        receiver: Receiver<BlitzShellEvent>,
        target: Option<u32>,
        clock: Arc<FrameClock>,
        tabs: Tabs<Box<dyn Document>>,
        links: LinkNav,
        scheme: ColorScheme,
    ) -> Self {
        Self {
            inner: BlitzApplication::new(proxy.clone(), receiver),
            clock,
            target,
            proxy,
            tabs,
            entry: Entry::None,
            dropdown: AddressDropdown::default(),
            address_selection: AddressSelection::default(),
            mods: ModifiersState::empty(),
            links,
            store: Store::new(),
            removed: None,
            session: Session::new(),
            pending: None,
            restoring: None,
            restore_warning: None,
            swallow_release: false,
            tab_drag: None,
            dismissed_button: None,
            paste_wanted: false,
            copy_wanted: None,
            find_at: None,
            paste_serial: None,
            held_ours: Default::default(),
            titled: false,
            bar_next: None,
            refresh: None,
            refresh_chain: RefreshChain::default(),
            refresh_landing: false,
            title_until: None,
            quit: false,
            exit_owed: false,
            input_probe: false,
            scheme,
            typed: false,
            pending_scroll: None,
            abandoned: loading::Abandoned::default(),
            cap_noted: false,
        }
    }

    /// Swap the window's document for `page` and show its URL in the title. Successful web pages
    /// are visits; the two generated internal pages are not.
    fn show(&mut self, window_id: WindowId, page: Page, typed: bool) {
        self.dropdown.dismiss();
        self.address_selection = AddressSelection::default();
        // F019: the page being replaced still owes its visit; its label is final unless its scripts
        // never ran, and then the markup's title is all the store will get.
        self.record_pending_visit();
        // A page that is shown supersedes any request still in flight (D94).
        self.stop_pending();
        // The page on screen decides the next navigation's `Referer`; a page loaded outside a `Load`
        // (the startup target, a restore) has no landing to record it, so record it here.
        self.tabs
            .tab_mut()
            .nav
            .set_referrer_policy(page.referrer_policy);
        // The page it supersedes says goodbye before its engine is dropped (D220): a draft is saved, a
        // lock cleared, the last beacon sent. The first page of a window has nothing to say.
        if let Some(view) = self.inner.windows.get_mut(&window_id) {
            unload_document(&mut *view.doc);
        }
        // The new document is born with this tab's `window.name`; the tab keeps the cell, so a link,
        // a history move or a reload finds the name the page on screen wrote there.
        let window_name = self.tabs.tab().window_name.clone();
        let doc = self.make_doc(&page, window_name);
        let label = page_label(&doc, &page.url);
        // T4: only an address the user typed is recorded as such; everything else — a link, a script,
        // a redirect, a meta refresh, a restored tab — is a page's record, which Enter will not take.
        // F019: the write waits for the label the page has once its due scripts have run.
        if !page.failed && !page.url.starts_with("meow://") {
            self.tabs.owe_visit(page.url.clone(), typed);
        }
        self.tabs.tab_mut().label = label;
        // An automatic refresh's landing extends the chain; any navigation the user made — typed, a
        // link, history, reload — starts a new one, so coming back to a page is not a ping-pong.
        let automatic = std::mem::take(&mut self.refresh_landing);
        if !automatic {
            self.refresh_chain.reset();
        }
        self.refresh = if page.failed {
            None
        } else {
            let next = page
                .refresh
                .or_else(|| page_refresh(&doc, &page.target))
                // A refresh to the page itself at 0 s would be a fetch loop.
                .filter(|r| r.url.as_str() != page.target);
            // A chain that comes back to a URL it already refreshed to, at a very short wait, is a
            // ping-pong (A to B to A): the instruction is dropped and the page stays.
            match next {
                Some(refresh)
                    if self
                        .refresh_chain
                        .follow(refresh.url.as_str(), refresh.delay) =>
                {
                    Some((std::time::Instant::now() + refresh.delay, refresh.url))
                }
                _ => None,
            }
        };
        if let Some(view) = self.inner.windows.get_mut(&window_id) {
            view.replace_document(Box::new(doc), false);
        }
        // `replace_document` hands the new document the viewport of the one it replaced, so without
        // this a navigation would keep showing whatever zoom the previous document had.
        self.sync_viewport(window_id);
        // D143: a landed back/forward/reload may carry a scroll offset to restore. A fresh page arms
        // none, so a link navigation (or a fragment link) still starts at the top or the fragment; the
        // offset is applied on the first redraw, once the new document is laid out.
        self.pending_scroll = self.tabs.tab().nav.take_restore();
        self.refresh_title(window_id);
    }

    /// The active document's vertical scroll offset in CSS px, `0.0` when there is no window.
    fn current_scroll(&self, window_id: WindowId) -> f64 {
        self.inner
            .windows
            .get(&window_id)
            .map(|view| view.doc.inner().viewport_scroll().y)
            .unwrap_or(0.0)
    }

    /// Remember where the active tab's page is scrolled, on the entry being left (D143). Called just
    /// before a navigation that pushes, moves or reloads history, and when a tab is switched away.
    fn remember_scroll(&mut self, window_id: WindowId) {
        let y = self.current_scroll(window_id);
        self.tabs.tab_mut().nav.set_scroll(y);
    }

    /// Put the active tab's zoom and this run's colour scheme on the document in the window.
    /// `replace_document` carries the old document's viewport into the new one, so this runs after
    /// every document swap and after the window is first built, not only after a zoom key (which is
    /// also where Ctrl+Shift+D lands: the scheme lives here, not per tab).
    fn sync_viewport(&mut self, window_id: WindowId) {
        let zoom = self.tabs.zoom();
        let scheme = self.scheme;
        let Some(view) = self.inner.windows.get_mut(&window_id) else {
            return;
        };
        let mut doc = view.doc.inner_mut();
        doc.viewport_mut().set_zoom(zoom);
        doc.viewport_mut().color_scheme = scheme;
        // The viewport change queues a restyle; this repaints from it (as `scroll_key` does).
        drop(doc);
        view.request_redraw();
    }

    fn make_doc(&self, page: &Page, window_name: meow_shell::WindowName) -> PageDoc {
        let early = EarlyRedraw::new(self.proxy.clone());
        // F019: the window's build, with the scripts due — the page paints first and
        // `Shell::run_due_scripts` runs them on the next turn.
        let mut doc = build_page_with_referrer_unscripted(
            &page.html,
            &page.target,
            Some(early.clone()),
            page.script_policy.as_ref(),
            page.referrer.as_deref(),
            window_name,
            page.charset,
            Some(&page.content_type),
            page.last_modified.as_deref(),
        );
        doc.set_navigation_provider(Arc::new(self.links.clone()));
        doc.deliver_pending_navigation(&self.links);
        doc.set_certificate_page(page.certificate.clone());
        early.bind(doc.id());
        doc
    }

    /// A same-document fragment navigation: a script's `location.hash = …` (`marked`) never loads,
    /// and an unmarked request that is the page on screen with another fragment scrolls the way a
    /// clicked `#link` is. Either way the page is scrolled to the fragment — or to the top for an
    /// empty one — and keeps its document; `false` for any other URL, which then loads as usual.
    fn fragment_navigation(
        &mut self,
        window_id: WindowId,
        url: &meow_nav::Url,
        marked: bool,
    ) -> bool {
        let Some(view) = self.inner.windows.get_mut(&window_id) else {
            return false;
        };
        // A page glides to its fragment (Smooth scrolling is the shell's); any other document jumps.
        let done = if let Some(page) =
            (&mut *view.doc as &mut dyn std::any::Any).downcast_mut::<PageDoc>()
        {
            page.glide_to_fragment(url, marked, Instant::now())
        } else {
            let mut doc = view.doc.inner_mut();
            scroll_to_fragment(&mut doc, url, marked)
        };
        if done {
            view.request_redraw();
            self.dropdown.dismiss();
        }
        done
    }

    /// The certificate page the window is showing, when the document on screen is one (D81). It is
    /// read from that document, not kept beside it, so a tab switch, a history move or a document swap
    /// cannot leave a stale grant behind: only the page the user is looking at answers.
    /// The document on screen's `form-action` policy, cloned for a POST: the shell's queue-time check
    /// judges the action the form named, and `meow-net` judges every redirect hop with this copy.
    fn active_script_policy(&self) -> Option<meow_net::ScriptPolicy> {
        let view = self.inner.windows.values().next()?;
        let any = view.doc.as_ref() as &dyn std::any::Any;
        any.downcast_ref::<PageDoc>()?.script_policy().cloned()
    }

    fn showing_certificate(&self) -> Option<CertPage> {
        let view = self.inner.windows.values().next()?;
        let any = view.doc.as_ref() as &dyn std::any::Any;
        any.downcast_ref::<PageDoc>()?.certificate_page().cloned()
    }

    /// Whether a background tab — a `target=_blank` link or a form — may open: the strip must have room.
    /// A form checked only after its POST started would send it and then throw the result away, so the
    /// guard runs before `open_form_next` (033ffbc review item 3).
    fn background_tab_fits(tabs_full: bool) -> bool {
        !tabs_full
    }

    /// The one line put in the window title when an open is refused at the cap.
    fn tab_limit_message() -> String {
        format!("tab limit ({}) reached", meow_shell::session::MAX_OPEN_TABS)
    }

    /// Print the tab list to stderr, for a terminal user and the tests; the drawn strip shows the same.
    fn report_tabs(&self) {
        eprintln!("tabs: {}", self.tabs.list());
    }

    fn refresh_title(&self, window_id: WindowId) {
        // D54: the title follows every tab and navigation change, so this is where the crash
        // report's snapshot of every tab's URL is kept current — one place, not one per action.
        crash::remember(&self.tabs.urls());
        // T3: the same changes are when the session file is saved, atomically. Only a URL a cold
        // GET can reopen is written (never a form POST's result, never a local file), and the saved
        // tabs still queued for the restore are written too (batch-6 T3).
        self.session.save(&self.session_urls());
        let title = self.window_title();
        self.set_title(window_id, &title);
    }

    /// The title every `set_title` in this shell shows: the entry's or tab's own title, with the
    /// launch's warning after it when the last run's tabs stayed closed (`Session::launch_restore`).
    fn window_title(&self) -> String {
        let title = entry_title(&self.entry, &self.tabs.title(), &self.find_title());
        match self.restore_warning {
            Some(warning) => format!("{title} — {warning}"),
            None => title,
        }
    }

    /// Record the visit the active tab owes, under the label that tab has now (F019): its due
    /// scripts have run by the time the window asks, so the title they set is the one history keeps.
    /// A page whose scripts never ran (the next page replaced it first) is recorded with the markup's
    /// title, which is all there is; the visit stays with the tab that showed the page, so a switch
    /// cannot file it under the tab that became active.
    fn record_pending_visit(&mut self) {
        let Some((visit, label)) = self.tabs.take_visit() else {
            return;
        };
        if visit.typed {
            self.store.record_typed(&visit.url, &label);
        } else {
            self.store.record_visit(&visit.url, &label);
        }
    }

    /// F019 steps 3 and 4: run the scripts the builds left due — the page in the window, then the
    /// pages of the tabs behind it, which are loaded but never painted — and take the label each page
    /// has after them. It runs at the top of the turn, so the first frame paints the parsed document
    /// and the scripts land a frame later; the page's queued navigation is delivered by
    /// [`meow_shell::run_scripts_and_label`], and the visit the page's `show` owed history is written
    /// once its label is the script's.
    fn run_due_scripts(&mut self, window_id: WindowId) {
        let mut relabelled = false;
        // The page in the window: the active tab's document. Its label is the one its scripts leave.
        let fallback = self
            .tabs
            .tab()
            .nav
            .current()
            .map(ToString::to_string)
            .unwrap_or_default();
        let mut active_label = None;
        {
            let Some(view) = self.inner.windows.get_mut(&window_id) else {
                return;
            };
            let any = &mut *view.doc as &mut dyn std::any::Any;
            if let Some(page) = any.downcast_mut::<PageDoc>()
                && page.scripts_due()
            {
                // The scripts' bytes arrive off this thread; until they have, the window keeps
                // painting and taking keys, and the fetch's end wakes the loop to run them here.
                let proxy = self.proxy.clone();
                page.prefetch_scripts(move || proxy.wake_up());
            }
            if let Some(page) = any.downcast_mut::<PageDoc>()
                && page.scripts_due()
                && page.scripts_ready()
            {
                // Heavy pages run their scripts in slices: one slice a turn, then the window paints
                // what they built so far and takes input, and the wake below brings the next turn.
                active_label = meow_shell::run_script_slice_and_label(
                    page,
                    &self.links,
                    &fallback,
                    meow_shell::SCRIPT_SLICE,
                );
                if active_label.is_none() {
                    self.proxy.wake_up();
                }
                // What a script built is what the next frame shows.
                view.request_redraw();
            }
        }
        if let Some(label) = active_label {
            self.tabs.tab_mut().label = label;
            // F019 step 4: the visit `show` owed history is recorded under the script's title.
            self.record_pending_visit();
            relabelled = true;
        }

        // The tabs behind the active one: nothing paints them, so their scripts are not tied to a
        // frame. They run here all the same — the tab must be scripted before the user switches to
        // it, and the budget its engine was made with is already counting down.
        let links = self.links.clone();
        let proxy = self.proxy.clone();
        self.tabs.for_each_parked(|nav, label, doc| {
            let any = &mut **doc as &mut dyn std::any::Any;
            let Some(page) = any.downcast_mut::<PageDoc>() else {
                return;
            };
            if !page.scripts_due() {
                return;
            }
            let waker = proxy.clone();
            page.prefetch_scripts(move || waker.wake_up());
            if !page.scripts_ready() {
                return;
            }
            let fallback = nav.current().map(ToString::to_string).unwrap_or_default();
            // A tab behind the active one runs in slices too, so its scripts never hold the window
            // the user is looking at for longer than one slice a turn.
            match meow_shell::run_script_slice_and_label(
                page,
                &links,
                &fallback,
                meow_shell::SCRIPT_SLICE,
            ) {
                Some(done) => {
                    *label = done;
                    relabelled = true;
                }
                None => proxy.wake_up(),
            }
        });
        // F019 step 4: a background tab's page owes its visit once the parked scripts above have
        // set its final label.
        for (visit, label) in self.tabs.take_parked_visits() {
            self.store.record_visit(&visit.url, &label);
        }

        if relabelled {
            self.refresh_title(window_id);
        }
    }

    /// Show a page that needed no network, or start a GET/POST on its own thread (D94).
    fn apply_next(&mut self, window_id: WindowId, next: Next) {
        self.dropdown.dismiss();
        self.address_selection = AddressSelection::default();
        let typed = std::mem::take(&mut self.typed);
        match next {
            Next::Page(page) => self.show(window_id, page, typed),
            Next::Load(load) => self.start_load(window_id, load, None, typed),
        }
    }

    /// Start `load` on a worker so the event loop keeps painting; the title says what is loading. Any
    /// earlier request is abandoned first: only one navigation is in flight per window.
    fn start_load(
        &mut self,
        window_id: WindowId,
        load: meow_shell::nav::Load,
        new_tab: Option<Navigator>,
        typed: bool,
    ) {
        self.stop_pending();
        let proxy = self.proxy.clone();
        let Some(pending) = Loading::start(load, move || proxy.wake_up(), self.abandoned.clone())
        else {
            eprintln!("meow-shell: cannot start the load thread");
            return;
        };
        // A background tab's load does not replace the active tab's title.
        if new_tab.is_none() {
            self.set_title(window_id, &loading::title(pending.url()));
        }
        self.pending = Some(Pending {
            loading: pending,
            new_tab,
            typed,
            started: Instant::now(),
        });
    }

    /// Collect a finished load: record and show it, or add the background tab it was opening. A load
    /// that has not answered yet is left alone.
    fn poll_load(&mut self) {
        let Some(done) = self
            .pending
            .as_ref()
            .and_then(|pending| pending.loading.poll())
        else {
            return;
        };
        let Some(pending) = self.pending.take() else {
            return;
        };
        let Some(window_id) = self.inner.windows.keys().next().copied() else {
            return;
        };
        // A form POST refused on a redirect hop lands nothing: the same no-request refusal the queue
        // path makes, so the page on screen and its history stay; only the loading title is put back.
        if done.refused() {
            self.refresh_title(window_id);
            return;
        }
        match pending.new_tab {
            Some(mut nav) => {
                if self.tabs.is_full() {
                    self.set_title(window_id, &Self::tab_limit_message());
                    return;
                }
                let page = nav.land(done);
                // A background tab is a new browsing context: its own name cell, starting "".
                let window_name = meow_shell::new_window_name();
                let doc = self.make_doc(&page, window_name.clone());
                let label = page_label(&doc, &page.url);
                let index = self.tabs.open_named(nav, Box::new(doc), label, window_name);
                // F019: a background page owes its visit once its parked scripts have run; a failed
                // landing owes nothing, as on the active path.
                if !page.failed {
                    self.tabs.owe_visit_at(index, page.url, false);
                }
                self.report_tabs();
                self.session.save(&self.session_urls());
                self.refresh_title(window_id);
            }
            None => {
                let page = self.tabs.tab_mut().nav.land(done);
                self.show(window_id, page, pending.typed);
            }
        }
    }

    /// What a press of `button` at (`x`, `y`) device pixels does on the drawn tab strip: `None` when the
    /// strip is not under it (or not shown), so the press is the page's.
    fn strip_press(
        &self,
        window_id: WindowId,
        x: f64,
        y: f64,
        button: StripButton,
    ) -> Option<StripAction> {
        let renderer = &self.inner.windows.get(&window_id)?.renderer;
        strip_action(
            &renderer.tabs,
            renderer.state.scale,
            renderer.width(),
            x,
            y,
            button,
        )
    }

    /// Give the page the room the tab strip takes (The tab strip has its own room and buttons): the
    /// strip's height as the view's top inset, so blitz-shell lays the page out under the strip, paints
    /// it there and maps the pointer past it. blitz-shell resets the inset on a resize, so this runs
    /// after every window event, and after the strip appears or goes.
    fn apply_page_inset(&mut self, window_id: WindowId) {
        let Some(view) = self.inner.windows.get_mut(&window_id) else {
            return;
        };
        let top = chrome_inset(&view.renderer.tabs, view.window.scale_factor());
        if view.safe_area_insets.top == top {
            return;
        }
        view.safe_area_insets.top = top;
        let size = view.window.surface_size();
        let insets = view.safe_area_insets;
        view.with_viewport(|viewport| {
            viewport.window_size = (
                size.width.saturating_sub(insets.left + insets.right),
                size.height.saturating_sub(insets.top + insets.bottom),
            );
        });
        view.request_redraw();
    }

    /// What the drawn address field shows (The address bar is a drawn field): the text being typed
    /// and its caret while the address bar is open, the tab's address otherwise.
    fn address_field(&self) -> AddressField {
        match &self.entry {
            Entry::Address(entry) => AddressField {
                text: entry.text.clone(),
                caret: Some(entry.at()),
            },
            _ => AddressField {
                text: self
                    .tabs
                    .tab()
                    .nav
                    .current()
                    .map(ToString::to_string)
                    .unwrap_or_default(),
                caret: None,
            },
        }
    }

    /// Keep the drawn address field on the address bar and the tab; a change is one more repaint.
    fn sync_address(&mut self, window_id: WindowId) {
        let field = self.address_field();
        let selection = match &self.entry {
            Entry::Address(entry) => entry.range(),
            _ => None,
        };
        self.dropdown
            .update(field.caret.map(|_| field.text.as_str()), &self.store);
        let Some(view) = self.inner.windows.get_mut(&window_id) else {
            return;
        };
        if view.renderer.address.as_ref() != Some(&field)
            || view.renderer.dropdown != self.dropdown
            || view.renderer.address_selection != selection
        {
            view.renderer.address = Some(field);
            view.renderer.dropdown = self.dropdown.clone();
            view.renderer.address_selection = selection;
            view.request_redraw();
        }
    }

    /// A left press at (`x`, `y`) device pixels on the stop button while the active tab loads: stop
    /// the load, as Esc does. `false` when the button is not there or not under the press.
    fn stop_press(&mut self, window_id: WindowId, x: f64, y: f64) -> bool {
        if self.pending.is_none() {
            return false;
        }
        let Some(view) = self.inner.windows.get(&window_id) else {
            return false;
        };
        let renderer = &view.renderer;
        let loading = renderer.state.loading_since.is_some();
        let press = row_press(
            &renderer.tabs,
            renderer.state.scale,
            renderer.width(),
            loading,
            x,
            y,
        );
        if press != RowPress::Stop {
            return false;
        }
        self.stop_load(window_id);
        true
    }

    fn address_press(&mut self, window_id: WindowId, x: f64, y: f64) -> bool {
        let Some(view) = self.inner.windows.get(&window_id) else {
            return false;
        };
        let renderer = &view.renderer;
        let scale = renderer.state.scale;
        let row = address_row(&renderer.tabs, scale, renderer.width());
        if !row.contains(kurbo::Point::new(x, y)) {
            return false;
        }
        if !matches!(self.entry, Entry::Address(_)) {
            self.entry = Entry::address(self.tabs.tab().nav.current().map(|u| u.to_string()));
        }
        let renderer = &self
            .inner
            .windows
            .get(&window_id)
            .expect("checked above")
            .renderer;
        if let Entry::Address(entry) = &mut self.entry {
            let caret = address_caret_at(&renderer.tabs, scale, renderer.width(), &entry.text, x);
            self.address_selection.press(entry, caret, Instant::now());
        }
        self.refresh_title(window_id);
        self.sync_address(window_id);
        true
    }

    fn address_drag(&mut self, window_id: WindowId, x: f64) -> bool {
        let Some(view) = self.inner.windows.get(&window_id) else {
            return false;
        };
        let Entry::Address(entry) = &mut self.entry else {
            return false;
        };
        let renderer = &view.renderer;
        let caret = address_caret_at(
            &renderer.tabs,
            renderer.state.scale,
            renderer.width(),
            &entry.text,
            x,
        );
        if !self.address_selection.drag(entry, caret) {
            return false;
        }
        self.refresh_title(window_id);
        self.sync_address(window_id);
        true
    }

    fn open_address(&mut self, window_id: WindowId, input: &str) {
        self.entry = Entry::None;
        self.typed = true;
        let next = if matches!(input.trim(), "about:help" | HELP_URL) {
            Next::Page(help_page_for_window())
        } else {
            self.remember_scroll(window_id);
            self.tabs.tab_mut().nav.enter_next(input)
        };
        self.apply_next(window_id, next);
        self.sync_address(window_id);
    }

    /// Close the active tab, as Ctrl+W does; the last one sets `quit`.
    fn close_active_tab(&mut self, window_id: WindowId) {
        self.dropdown.dismiss();
        self.address_selection = AddressSelection::default();
        // F019: the tab being closed owes its visit first, under its own label.
        self.record_pending_visit();
        // Closing the active tab abandons its pending navigation (a navigation fetches on a worker
        // thread, so a slow server cannot freeze the window).
        self.cancel_current_load(window_id);
        let windows = &mut self.inner.windows;
        if self.tabs.close(|new| {
            let mut old = swap_doc(windows, window_id, new);
            // The closed tab's document is dropped here; say goodbye to it first (a document hears
            // `beforeunload` then `unload` before the shell replaces or drops it).
            unload_document(&mut *old);
            old
        }) {
            self.refresh = None;
            self.report_tabs();
            // The neighbour that took the closed tab's place has its own zoom.
            self.sync_viewport(window_id);
            self.refresh_title(window_id);
        } else {
            self.quit = true;
        }
    }

    /// Close tab `i` from the strip: the active tab through the Ctrl+W path, a tab behind it without
    /// moving the window off the tab on screen. The closed page is unloaded and its owed visit kept.
    fn close_tab_at(&mut self, window_id: WindowId, i: usize) {
        if i == self.tabs.active() {
            self.close_active_tab(window_id);
            return;
        }
        let Some((mut doc, visit)) = self.tabs.close_background(i) else {
            return;
        };
        unload_document(&mut *doc);
        if let Some((visit, label)) = visit {
            if visit.typed {
                self.store.record_typed(&visit.url, &label);
            } else {
                self.store.record_visit(&visit.url, &label);
            }
        }
        self.report_tabs();
        self.session.save(&self.session_urls());
        self.refresh_title(window_id);
    }

    /// Keep the drawn tab strip on the window's tabs, and show the loading bar while the active tab's
    /// navigation is in flight, kept moving by a repaint every [`BAR_FRAME`], merged with whatever the
    /// loop already waits for. A background tab's load draws no bar, as it leaves the title alone.
    fn sync_chrome(&mut self, event_loop: &dyn ActiveEventLoop) {
        if let Some(window_id) = self.inner.windows.keys().next().copied() {
            self.sync_address(window_id);
        }
        let since = self
            .pending
            .as_ref()
            .filter(|pending| pending.new_tab.is_none())
            .map(|pending| pending.started);
        let strip = TabStrip {
            labels: self.tabs.labels(),
            active: self.tabs.active(),
        };
        let strip = if let Some(drag) = &self.tab_drag {
            drag.preview(strip)
        } else {
            strip
        };
        let Some(view) = self.inner.windows.values_mut().next() else {
            return;
        };
        let scale = view.window.scale_factor();
        // The strip follows every tab change and title; a change is one more repaint.
        let strip_changed =
            view.renderer.tabs.labels != strip.labels || view.renderer.tabs.active != strip.active;
        if strip_changed {
            view.renderer.tabs = strip;
        }
        // The strip appearing or going moves the page by its height.
        let window_id = view.window.id();
        if strip_changed {
            self.apply_page_inset(window_id);
        }
        let Some(view) = self.inner.windows.values_mut().next() else {
            return;
        };
        let state = &mut view.renderer.state;
        let changed = strip_changed || state.loading_since != since || state.scale != scale;
        state.loading_since = since;
        state.scale = scale;
        let Some(_) = since else {
            self.bar_next = None;
            if changed {
                view.request_redraw();
            }
            return;
        };
        let now = Instant::now();
        if changed || self.bar_next.is_none_or(|next| next <= now) {
            view.request_redraw();
            self.bar_next = Some(now + BAR_FRAME);
        }
        if let Some(next) = self.bar_next {
            let flow = match event_loop.control_flow() {
                ControlFlow::WaitUntil(t) => ControlFlow::WaitUntil(t.min(next)),
                _ => ControlFlow::WaitUntil(next),
            };
            event_loop.set_control_flow(flow);
        }
    }

    /// True while a load the user typed is in flight (U1).
    fn typed_load_pending(&self) -> bool {
        self.pending.as_ref().is_some_and(|pending| pending.typed)
    }

    /// Abandon the request in flight, if any (Esc, a tab change, or a page that supersedes it).
    fn stop_pending(&mut self) {
        if let Some(pending) = self.pending.take() {
            pending.loading.stop();
        }
    }

    /// One line, once per episode, when the abandoned-load cap refuses a page's own navigation (F4): a
    /// page that navigates in a loop must not flood the terminal with the same sentence.
    fn note_abandoned_cap(&mut self) {
        if std::mem::replace(&mut self.cap_noted, true) {
            return;
        }
        eprintln!(
            "meow-shell: a page's own navigation is paused until its {} abandoned loads return",
            loading::MAX_ABANDONED
        );
    }

    /// Esc: stop the load and put the active tab's own title back; the page on screen stays.
    fn stop_load(&mut self, window_id: WindowId) {
        self.stop_pending();
        // A history move that never landed is forgotten (U7), so Back steps from the page on screen.
        self.tabs.tab().nav.forget_moves();
        self.refresh_title(window_id);
    }

    /// A tab change or close takes the active tab's pending navigation with it: landing it in the new
    /// active tab would show one tab's page in another.
    fn cancel_current_load(&mut self, window_id: WindowId) {
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.new_tab.is_none())
        {
            self.stop_load(window_id);
        }
    }

    /// Start fetching the saved tabs on a worker, now that the window exists (batch-6 T3). Each page
    /// comes back through `Restoring::rx` and `about_to_wait` opens it as a tab; nothing here waits for
    /// a server, so a dead one costs its own tab and never the window.
    fn start_restore(&mut self, urls: Vec<String>) {
        if urls.is_empty() {
            return;
        }
        let (tx, rx) = channel();
        let proxy = self.proxy.clone();
        // F6: only the first MAX_TABS are fetched; the rest stay in `Restoring::urls` and are saved back.
        let wanted: Vec<String> = urls
            .iter()
            .take(meow_shell::session::MAX_TABS)
            .cloned()
            .collect();
        std::thread::Builder::new()
            .name("meow-restore".to_owned())
            .spawn(move || {
                for url in wanted {
                    let page = fetch_page(&url);
                    if tx.send((url, page)).is_err() {
                        return; // the window is gone; there is no tab left to open
                    }
                    proxy.wake_up();
                }
            })
            // A thread that cannot start costs the restored tabs, never the window.
            .ok();
        self.restoring = Some(Restoring { rx, urls });
    }

    /// Open the next saved tab that has landed (batch-6 T3): the first one takes the start page's place
    /// in the active tab, the rest open behind it. A tab that cannot be loaded is skipped, as before.
    fn poll_restore(&mut self, window_id: WindowId) {
        if self.typed_load_pending() {
            return;
        }
        let Some(restoring) = self.restoring.as_mut() else {
            return;
        };
        let Ok((url, page)) = restoring.rx.try_recv() else {
            return;
        };
        let (
            html,
            final_url,
            script_policy,
            refresh,
            referrer_policy,
            charset,
            content_type,
            last_modified,
        ) = match page {
            // `fetch_page` has already decided what a 4xx/5xx body is and put the status in its
            // title (N1, F011/3); a body that is not a page is an error and the tab is kept. The
            // `refresh` the response carried comes along too (B2).
            Ok(fetched) => (
                fetched.html,
                fetched.final_url,
                fetched.script_policy,
                fetched.refresh,
                fetched.referrer_policy,
                fetched.charset,
                fetched.content_type,
                fetched.last_modified,
            ),
            Err(error) => {
                eprintln!("meow-shell: cannot restore {url}: {error}");
                return;
            }
        };
        // F3: as at startup, the page lives at the URL the body came from after redirects.
        let page = Page {
            target: final_url.clone(),
            url: final_url,
            html,
            failed: false,
            refused: false,
            downloaded: false,
            certificate: None,
            script_policy,
            refresh,
            referrer: None,
            referrer_policy,
            charset,
            content_type,
            last_modified,
        };
        // The start page has no history entry yet, so the first saved page takes its place; every later
        // one is a tab of its own, and that tab's history starts at the URL it shows.
        if self.tabs.tab().nav.current().is_none() {
            self.tabs.tab_mut().nav.start(&page.url);
            // Replacing the start page cannot be refused, so its URL leaves the queue before `show`
            // saves the session (5262006 after-promotion 3).
            if let Some(restoring) = self.restoring.as_mut() {
                meow_shell::session::landed(&mut restoring.urls, &url, true);
            }
            self.show(window_id, page, false);
        } else {
            let mut nav = self.tabs.tab().nav.sibling();
            nav.start(&page.url);
            self.open_tab(window_id, nav, &page, Some(&url));
        }
    }

    /// Add `nav`'s page as a tab behind the active one, and save the session: a background tab changes
    /// the session without changing the active tab's title. At the cap only the title changes, and
    /// `false` tells a restore to keep its URL. `restored` is that URL: it leaves the saved queue only
    /// once the tab is really open (5262006 after-promotion 3), so a refusal at the cap keeps it for the
    /// next save instead of consuming it.
    fn open_tab(
        &mut self,
        window_id: WindowId,
        mut nav: Navigator,
        page: &Page,
        restored: Option<&str>,
    ) -> bool {
        if self.tabs.is_full() {
            self.set_title(window_id, &Self::tab_limit_message());
            return false;
        }
        // The new tab starts on `page`, and its first navigation must follow the same policy.
        nav.set_referrer_policy(page.referrer_policy);
        let window_name = meow_shell::new_window_name();
        let doc = self.make_doc(page, window_name.clone());
        let label = page_label(&doc, &page.url);
        self.tabs.open_named(nav, Box::new(doc), label, window_name);
        self.report_tabs();
        if let (Some(url), Some(restoring)) = (restored, self.restoring.as_mut()) {
            meow_shell::session::landed(&mut restoring.urls, url, true);
        }
        self.session.save(&self.session_urls());
        true
    }

    /// The new active tab used by Ctrl+T and Ctrl+Shift+T: the start page in a sibling navigator. A
    /// reopened URL is loaded at once through the same address-bar path a typed URL takes; a plain new
    /// tab leaves the address bar open instead.
    fn new_tab(&mut self, window_id: WindowId, url: Option<String>) {
        let nav = self.tabs.tab().nav.sibling();
        let start = Page::generated(START_URL, self.store.start_page());
        let window_name = meow_shell::new_window_name();
        let doc = self.make_doc(&start, window_name.clone());
        let i = self
            .tabs
            .open_named(nav, Box::new(doc), "New tab".into(), window_name);
        self.switch_tab(window_id, i);
        self.entry.drop_find();
        match url {
            Some(url) => {
                let next = self.tabs.tab_mut().nav.enter_next(&url);
                self.apply_next(window_id, next);
            }
            None => {
                let entry = UrlEntry::seed(String::new());
                self.set_title(window_id, &entry.title());
                self.entry = Entry::Address(entry);
            }
        }
    }

    /// Every URL a restart should reopen (batch-6 T3): the tabs' own, then the saved ones still queued —
    /// the window opens before they load, so until their page lands they are not tabs.
    fn session_urls(&self) -> Vec<String> {
        let mut urls = self.tabs.restore_urls();
        if let Some(restoring) = &self.restoring {
            urls.extend(restoring.urls.iter().cloned());
        }
        urls
    }

    /// Ctrl+F prompt, or the search status while find mode stays open after Enter.
    /// A file input on the page found no chooser to ask: open the address field as its path prompt.
    fn open_file_prompt(&mut self, window_id: WindowId) {
        let Some(view) = self.inner.windows.get_mut(&window_id) else {
            return;
        };
        let Some(page) = (&mut *view.doc as &mut dyn std::any::Any).downcast_mut::<PageDoc>()
        else {
            return;
        };
        let Some(prompt) = page.take_file_prompt() else {
            return;
        };
        let doc = page.inner().id();
        self.entry = Entry::File {
            prompt,
            doc,
            path: UrlEntry::seed(String::new()),
        };
        self.refresh_title(window_id);
    }

    /// Say in the title why a file was not taken or a form not sent.
    fn show_notice(&self, window_id: WindowId) {
        if let Some(message) = meow_shell::file_picker::take_notice() {
            self.set_title(window_id, &message);
        }
    }

    /// Enter in the file prompt: hand the typed path, or with `multiple` the `;`-separated paths, to
    /// the input it was opened for, if the window still shows that document. A path that is not a
    /// readable file is refused and the input keeps what it had.
    fn attach_typed_files(
        &mut self,
        window_id: WindowId,
        prompt: FilePrompt,
        doc: usize,
        text: &str,
    ) {
        // One path, or with `multiple` the `;`-separated ones.
        let parts: Vec<&str> = if prompt.multiple {
            text.split(';').collect()
        } else {
            vec![text]
        };
        let paths: Vec<std::path::PathBuf> = parts
            .into_iter()
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .map(std::path::PathBuf::from)
            .collect();
        let Some(view) = self.inner.windows.get_mut(&window_id) else {
            return;
        };
        let Some(page) = (&mut *view.doc as &mut dyn std::any::Any).downcast_mut::<PageDoc>()
        else {
            return;
        };
        if page.inner().id() != doc {
            return;
        }
        if page.attach_files(prompt.input, &paths) {
            view.request_redraw();
        }
    }

    fn find_title(&self) -> String {
        let Entry::Find { query, status } = &self.entry else {
            return String::new();
        };
        if let Some(status) = status {
            return status.clone();
        }
        let hint = "(Enter finds, Esc leaves)";
        format!("Find: {}  {hint}", query.shown())
    }

    /// Enter in find mode: the first match at or below the viewport top, wrapping to the first.
    fn run_find(&mut self, window_id: WindowId) {
        let Entry::Find { query, status } = &self.entry else {
            return;
        };
        let needle = query.text.clone();
        let current = match &self.find_at {
            Some((last, at)) if status.is_some() && *last == needle => Some(*at),
            _ => None,
        };
        if needle.is_empty() {
            if let Entry::Find { status, .. } = &mut self.entry {
                *status = None;
            }
            return;
        }
        let line = {
            let Some(view) = self.inner.windows.get_mut(&window_id) else {
                return;
            };
            let mut doc = view.doc.inner_mut();
            let scroll = doc.viewport_scroll().y;
            let Some(step) = find_after(&doc, &needle, scroll, current) else {
                return;
            };
            if step.scroll_delta.abs() > 0.5 {
                doc.scroll_viewport_by(0.0, step.scroll_delta);
            }
            // The match is the page's selection now: it is painted, and Ctrl+C copies it.
            select_match(&mut doc, step.found.as_ref(), &needle);
            drop(doc);
            self.find_at = step.index.map(|i| (needle.clone(), i - 1));
            view.request_redraw();
            format!(
                "find: {needle} ({}/{})",
                step.index.unwrap_or(0),
                step.total_label
            )
        };
        if let Entry::Find { status, .. } = &mut self.entry {
            *status = Some(line);
        }
    }

    /// The link a press opens in a background tab: any link under the pointer for Ctrl or middle
    /// (`any`), else only a `target=_blank` one.
    fn background_link(&self, window_id: WindowId, any: bool) -> Option<Url> {
        let view = self.inner.windows.get(&window_id)?;
        let doc = view.doc.inner();
        if any {
            hovered_link(&doc)
        } else {
            hovered_new_tab_link(&doc)
        }
    }

    /// Hand a plain press on a `target=_blank` link to the page, so its listeners run and may
    /// `preventDefault` the tab. True when a live page took the click; the background tab then comes
    /// from the navigation it queues. A document without a page wrapper has no listeners, so the
    /// caller opens the link itself.
    fn blank_link_click(&mut self, window_id: WindowId) -> bool {
        let Some(view) = self.inner.windows.get_mut(&window_id) else {
            return false;
        };
        let any = &mut *view.doc as &mut dyn std::any::Any;
        match any.downcast_mut::<PageDoc>() {
            Some(page) => page.blank_link_click(),
            None => false,
        }
    }

    /// Load `url` into a new tab behind the active one (D94: the fetch runs off the UI thread, and the
    /// tab is added when its page lands).
    fn open_background(&mut self, window_id: WindowId, url: Url) {
        if !Self::background_tab_fits(self.tabs.is_full()) {
            self.set_title(window_id, &Self::tab_limit_message());
            return;
        }
        let (nav, next) = self.tabs.tab().nav.open_link_next(url);
        match next {
            Next::Page(page) => {
                let window_name = meow_shell::new_window_name();
                let doc = self.make_doc(&page, window_name.clone());
                let label = page_label(&doc, &page.url);
                self.tabs.open_named(nav, Box::new(doc), label, window_name);
                self.report_tabs();
                // A background tab changes the saved session even though the active tab (and its
                // title) did not, so `refresh_title` is not reached here (T3).
                self.session.save(&self.session_urls());
            }
            Next::Load(load) => self.start_load(window_id, load, Some(nav), false),
        }
    }

    /// Show tab `i`: its document goes into the view, the one it replaces is kept for its tab.
    fn switch_tab(&mut self, window_id: WindowId, i: usize) {
        self.dropdown.dismiss();
        self.address_selection = AddressSelection::default();
        // F019: the tab being left owes its visit, recorded under its own label before another tab
        // becomes active — a switch is not a reason to lose it or to file it under the new title.
        self.record_pending_visit();
        // The old tab's pending navigation belongs to the old tab (D94).
        self.cancel_current_load(window_id);
        // D143: remember where the tab being left is scrolled, on its current entry, so a later
        // Back/Forward/Reload in it returns to that offset.
        self.remember_scroll(window_id);
        let switched = {
            let windows = &mut self.inner.windows;
            self.tabs.switch(i, |new| swap_doc(windows, window_id, new))
        };
        if switched {
            self.refresh = None;
            self.report_tabs();
            // The document moved into the view carries the outgoing tab's viewport; the tab we
            // switched to has its own zoom.
            self.sync_viewport(window_id);
        }
    }

    fn set_title(&self, window_id: WindowId, title: &str) {
        if let Some(view) = self.inner.windows.get(&window_id) {
            view.window.set_title(title);
        }
    }

    /// The clipboard's text into whichever entry is open (the address bar or find); none, if Esc closed
    /// it while the clipboard was read.
    fn paste_into_entry(&mut self, window_id: WindowId, clip: &str) {
        if !self.entry.is_open() {
            return;
        }
        self.entry.edit(|entry| entry.paste(clip));
        let title = self.window_title();
        self.set_title(window_id, &title);
        self.sync_address(window_id);
    }

    /// Returns true when the key was ours and must not reach the page.
    fn key(&mut self, window_id: WindowId, key: PhysicalKey, text: Option<&str>) -> bool {
        let PhysicalKey::Code(code) = key else {
            return self.entry.is_open();
        };
        // D94: Esc on a slow load abandons it and keeps the page on screen. While the address bar or
        // find is open, Esc still cancels that entry, so this comes after those checks.
        if code == KeyCode::Escape && !self.entry.is_open() && self.pending.is_some() {
            self.stop_load(window_id);
            return true;
        }
        let action = key_action(
            self.entry.is_open(),
            self.mods.control_key(),
            self.mods.alt_key(),
            self.mods.shift_key(),
            code,
            text,
        );
        if matches!(self.entry, Entry::Address(_)) {
            self.address_selection = AddressSelection::default();
            let plain = !(self.mods.control_key()
                || self.mods.alt_key()
                || self.mods.shift_key()
                || self.mods.meta_key());
            if self.dropdown.key(code, plain) {
                return true;
            }
        }
        let next = match action {
            Action::NewTab => {
                if self.tabs.is_full() {
                    self.set_title(window_id, &Self::tab_limit_message());
                    return true;
                }
                self.new_tab(window_id, None);
                return true;
            }
            Action::ViewSource => {
                // Ctrl+U: the current page's source in a new tab. A generated page (`meow://…`) has no
                // response behind it, so the key does nothing there.
                let Some(url) = self.tabs.tab().nav.current().map(|u| u.to_string()) else {
                    return true;
                };
                if !(url.starts_with("http://") || url.starts_with("https://")) {
                    return true;
                }
                if self.tabs.is_full() {
                    self.set_title(window_id, &Self::tab_limit_message());
                    return true;
                }
                self.new_tab(window_id, Some(format!("view-source:{url}")));
                return true;
            }
            Action::ReopenTab => {
                // Keep staging's cap: a refused reopen must not consume the URL in the stack.
                if self.tabs.is_full() {
                    self.set_title(window_id, &Self::tab_limit_message());
                    return true;
                }
                let Some(url) = self.tabs.reopen_tab() else {
                    return true;
                };
                self.new_tab(window_id, Some(url));
                return true;
            }
            Action::CloseTab => {
                self.close_active_tab(window_id);
                return true;
            }
            Action::NextTab | Action::PrevTab | Action::GotoTab(_) => {
                let i = match action {
                    Action::NextTab => self.tabs.next(),
                    Action::PrevTab => self.tabs.prev(),
                    Action::GotoTab(n) => n,
                    _ => unreachable!(),
                };
                self.switch_tab(window_id, i);
                self.refresh_title(window_id);
                return true;
            }
            Action::ZoomIn | Action::ZoomOut | Action::ZoomReset => {
                match action {
                    Action::ZoomIn => self.tabs.zoom_by(1),
                    Action::ZoomOut => self.tabs.zoom_by(-1),
                    _ => self.tabs.zoom_reset(),
                }
                self.sync_viewport(window_id);
                return true;
            }
            Action::Screenshot => {
                // The key only arrives in a window, though the render itself needs no window
                // (`tests/screenshot.rs` drives it from a laid-out document); the path stays in the
                // title for TITLE_HOLD, then the tab's own title comes back.
                let shown = {
                    let Some(view) = self.inner.windows.get_mut(&window_id) else {
                        return true;
                    };
                    let mut doc = view.doc.inner_mut();
                    match screenshot::pictures_dir() {
                        None => "Screenshot failed: $HOME is not set".to_owned(),
                        Some(dir) => {
                            let path = screenshot::path_for(&dir, std::time::SystemTime::now());
                            match screenshot::save(&mut doc, &path) {
                                Ok(path) => format!("Saved {}", path.display()),
                                Err(why) => format!("Screenshot failed: {why}"),
                            }
                        }
                    }
                };
                self.set_title(window_id, &shown);
                self.title_until = Some(Instant::now() + TITLE_HOLD);
                return true;
            }
            Action::ToggleDark => {
                // D67: flip this run's scheme; `sync_viewport` writes it onto the document in the
                // window, whose restyle re-evaluates `prefers-color-scheme` for the page and the
                // built-in pages alike. The title says which way for TITLE_HOLD, then reverts.
                self.scheme = scheme::toggle(self.scheme);
                meow_js::set_prefers_dark(self.scheme == ColorScheme::Dark);
                self.sync_viewport(window_id);
                let shown = match self.scheme {
                    ColorScheme::Dark => "Dark mode: on",
                    ColorScheme::Light => "Dark mode: off",
                };
                self.set_title(window_id, shown);
                self.title_until = Some(Instant::now() + TITLE_HOLD);
                return true;
            }
            Action::SelectAllPage => {
                // select-all is the page's, unless a text field has focus: then the field selects its
                // own text and the key must reach it (blitz-dom's text-input handling).
                let Some(view) = self.inner.windows.get_mut(&window_id) else {
                    return false;
                };
                let mut doc = view.doc.inner_mut();
                if page_wants_keys(&doc) {
                    return false;
                }
                let selected = select_all_text(&mut doc);
                drop(doc);
                if selected {
                    view.request_redraw();
                }
                return selected;
            }
            Action::FocusNext | Action::FocusPrev => {
                let back = action == Action::FocusPrev;
                if let Some(view) = self.inner.windows.get_mut(&window_id)
                    && focus_step(&mut view.doc.inner_mut(), back).is_some()
                {
                    view.request_redraw();
                }
                // Tab is the shell's either way: past either end there is nothing to focus, and
                // Blitz's own Tab handler would wrap the focus around the document instead.
                return true;
            }
            // Enter, or Space on a button, activates what has focus; anything else a Pass key does
            // (typing, scrolling) is unchanged.
            Action::Pass => return self.activation_or_scroll(window_id, code),
            Action::Swallow => None,
            Action::Focus => {
                self.dropdown = AddressDropdown::default();
                self.entry = Entry::address(self.tabs.tab().nav.current().map(|u| u.to_string()));
                None
            }
            Action::Find => {
                self.entry = Entry::find();
                self.set_title(window_id, &self.find_title());
                return true;
            }
            Action::Bookmark => {
                // Ctrl+D: bookmark the current page and flash the state for TITLE_HOLD, as
                // Ctrl+Shift+B does; a generated page has no address to keep. The key also ends
                // Ctrl+Shift+B's undo: what that slot holds is not offered again.
                self.removed = None;
                if let Some(url) = self.tabs.tab().nav.current().map(|u| u.to_string())
                    && !url.starts_with("meow://")
                {
                    let title = self.tabs.tab().label.clone();
                    self.store.bookmark(&url, &title);
                    self.set_title(window_id, bookmark_flash(true));
                    self.title_until = Some(Instant::now() + TITLE_HOLD);
                }
                return true;
            }
            Action::Unbookmark => {
                let Some(url) = self.tabs.tab().nav.current().map(|u| u.to_string()) else {
                    return true;
                };
                let message = if url.starts_with("meow://") {
                    "No bookmark removed"
                } else if let Some(removed) = self.store.unbookmark(&url) {
                    // The key is its own undo: the record it just took can go back with its own time
                    // while the page it names is still open.
                    self.removed = Some((url, removed));
                    bookmark_flash(false)
                } else if self.store.is_bookmarked(&url) {
                    // The rewrite failed, so the record is still in the file: do not offer to undo it.
                    "Cannot remove bookmark"
                } else {
                    undo_removed(&self.store, &mut self.removed, &url)
                };
                self.set_title(window_id, message);
                self.title_until = Some(Instant::now() + TITLE_HOLD);
                return true;
            }
            Action::ShowBookmarks | Action::ShowHistory => {
                let (url, html) = if action == Action::ShowBookmarks {
                    (BOOKMARKS_URL, self.store.bookmarks_page())
                } else {
                    (HISTORY_URL, self.store.history_page())
                };
                Some(Next::Page(Page::generated(url, html)))
            }
            Action::ShowHelp => Some(Next::Page(help_page_for_window())),
            Action::Type(t) => {
                self.entry.edit(|entry| entry.type_str(&t));
                None
            }
            Action::Backspace => {
                self.entry.edit(UrlEntry::backspace);
                None
            }
            Action::DeleteForward => {
                self.entry.edit(UrlEntry::delete_forward);
                None
            }
            Action::DeleteWord => {
                self.entry.edit(UrlEntry::delete_word);
                None
            }
            Action::Move(to) => {
                match &mut self.entry {
                    Entry::Address(entry) => entry.move_caret(to),
                    Entry::Find { query, .. } => query.move_caret(to),
                    Entry::File { path, .. } => path.move_caret(to),
                    Entry::None => {}
                }
                None
            }
            Action::Select(to) => {
                match &mut self.entry {
                    Entry::Address(entry) => entry.select_to(to),
                    Entry::Find { query, .. } => query.select_to(to),
                    Entry::File { path, .. } => path.select_to(to),
                    Entry::None => {}
                }
                None
            }
            Action::SelectAll => {
                match &mut self.entry {
                    Entry::Address(entry) => entry.select_all(),
                    Entry::Find { query, .. } => query.select_all(),
                    Entry::File { path, .. } => path.select_all(),
                    Entry::None => {}
                }
                None
            }
            Action::Paste => {
                self.paste_wanted = true;
                None
            }
            Action::Copy => {
                let text = match &self.entry {
                    Entry::Address(entry) => entry.selection().to_owned(),
                    Entry::Find { query, .. } => query.selection().to_owned(),
                    Entry::File { path, .. } => path.selection().to_owned(),
                    Entry::None => String::new(),
                };
                // Nothing selected copies nothing, and leaves the clipboard as it was.
                self.copy_wanted = (!text.is_empty()).then_some(text);
                None
            }
            Action::Cut => {
                let mut taken = String::new();
                self.entry.edit(|entry| taken = entry.cut());
                self.copy_wanted = (!taken.is_empty()).then_some(taken);
                None
            }
            Action::Cancel => {
                self.entry = Entry::None;
                None
            }
            Action::Submit if matches!(self.entry, Entry::Find { .. }) => {
                self.run_find(window_id);
                None
            }
            Action::Submit if matches!(self.entry, Entry::File { .. }) => {
                if let Entry::File { prompt, doc, path } =
                    std::mem::replace(&mut self.entry, Entry::None)
                {
                    self.attach_typed_files(window_id, prompt, doc, &path.text);
                }
                None
            }
            Action::Submit => {
                if let Entry::Address(entry) = &self.entry {
                    let input = self.dropdown.input(&entry.text).to_owned();
                    self.open_address(window_id, &input);
                }
                return true;
            }
            Action::AcceptHint => None,
            Action::Back => {
                self.remember_scroll(window_id);
                self.tabs.tab_mut().nav.back_next()
            }
            Action::Forward => {
                self.remember_scroll(window_id);
                self.tabs.tab_mut().nav.forward_next()
            }
            Action::Reload => {
                self.remember_scroll(window_id);
                self.tabs.tab().nav.reload_next()
            }
            Action::Home => {
                self.remember_scroll(window_id);
                self.tabs.tab_mut().nav.home_next()
            }
        };
        if let Some(next) = next {
            self.entry.drop_find();
            self.apply_next(window_id, next);
        } else if matches!(self.entry, Entry::Find { .. }) {
            self.set_title(window_id, &self.find_title());
        } else if let Entry::Address(entry) = &self.entry {
            self.set_title(window_id, &entry.title());
        } else {
            self.refresh_title(window_id);
        }
        true
    }

    /// A key the shell has no action of its own for. Enter or Space on the focused element activates
    /// it — a link loads through `Navigator::go`, a clicked button's submit travels the `LinkNav`
    /// queue, a checkbox or radio toggles (Space on either, Enter on a checkbox) — and everything
    /// else falls through to scrolling, then to the page.
    fn activation_or_scroll(&mut self, window_id: WindowId, code: KeyCode) -> bool {
        if !self.mods.control_key()
            && !self.mods.alt_key()
            && !self.mods.meta_key()
            && matches!(code, KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space)
        {
            let space = code == KeyCode::Space;
            // P2-7: the page's own document takes the key as a click, so its listeners run.
            let activation = match self.inner.windows.get_mut(&window_id) {
                Some(view) => {
                    let any = &mut *view.doc as &mut dyn std::any::Any;
                    match any.downcast_mut::<PageDoc>() {
                        Some(page) => page.activate(space),
                        None => activate(&mut view.doc.inner_mut(), space),
                    }
                }
                None => Activation::None,
            };
            match activation {
                Activation::Link(url) => {
                    // Enter on a focused link is the user's own navigation, so it may download. It goes
                    // through the navigator's `go_next` like a click, so the load runs off the window
                    // thread instead of freezing the event loop for the server's whole timeout.
                    self.remember_scroll(window_id);
                    let next = self.tabs.tab_mut().nav.go_next(url, Download::Allow);
                    self.apply_next(window_id, next);
                    return true;
                }
                Activation::NewTab(url) => {
                    self.open_background(window_id, url);
                    self.refresh_title(window_id);
                    return true;
                }
                Activation::Clicked => return true,
                // Nothing focused to activate: Space scrolls, Enter does nothing here.
                Activation::None => {}
            }
        }
        self.scroll_key(window_id, code)
    }

    /// Keyboard scrolling; true when the key was a scroll key and no page text field wants it.
    fn scroll_key(&mut self, window_id: WindowId, code: KeyCode) -> bool {
        if self.mods.control_key() || self.mods.alt_key() || self.mods.meta_key() {
            return false;
        }
        let Some(scroll) = scroll_for_key(code, self.mods.shift_key()) else {
            return false;
        };
        let Some(view) = self.inner.windows.get_mut(&window_id) else {
            return false;
        };
        let Some(page) = (&mut *view.doc as &mut dyn std::any::Any).downcast_mut::<PageDoc>()
        else {
            return false;
        };
        if page_wants_keys(&page.inner()) {
            return false;
        }
        let height = {
            let doc = page.inner();
            f64::from(doc.viewport().window_size.1) / doc.viewport().scale_f64()
        };
        // Smooth scrolling is the shell's: the key starts (or retargets) a glide, whose first frame
        // is applied now and the rest on the loop's frame clock (`about_to_wait`).
        page.scroll_smooth(scroll, height, Instant::now());
        view.request_redraw();
        true
    }

    // Blitz also paints the first frame when the renderer signals ResumeReady.
    fn dispatch_proxy(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.inner.proxy_wake_up(event_loop);
        self.check_present(event_loop);
    }

    fn check_present(&mut self, event_loop: &dyn ActiveEventLoop) -> bool {
        let result = self
            .inner
            .windows
            .values()
            .try_for_each(|view| view.renderer.inner().present_result());
        self.clock.exit.after_present(result, || {
            // Drop the Wayland surface while the event loop is still alive.
            self.inner.windows.clear();
            event_loop.exit();
        })
    }

    fn add_window(&mut self, window: WindowConfig<WindowRend>) {
        self.inner.add_window(window);
        // The View seeds its viewport from winit's theme (`Light` when the backend reports none); the
        // scheme this run detected, and Ctrl+Shift+D owns, is written on top before the first paint.
        let ids: Vec<WindowId> = self.inner.windows.keys().copied().collect();
        for id in ids {
            self.sync_viewport(id);
        }
    }

    /// Whether the page in `window_id` still has scripts to run (waiting for their bytes).
    fn scripts_owed(&self, window_id: WindowId) -> bool {
        self.inner.windows.get(&window_id).is_some_and(|view| {
            (&*view.doc as &dyn std::any::Any)
                .downcast_ref::<PageDoc>()
                .is_some_and(PageDoc::scripts_due)
        })
    }

    /// One step of `--input-probe`, after frame `rendered` was painted. Frame 1 is the parsed page;
    /// its scripts (which focus the probe input) run before frame 2, after which the probe's events
    /// go through this window's own `window_event`, the path a person's input takes. Each line prints
    /// the frame after the events it reports, and each step asks for the next frame, since nothing
    /// else on a still page would:
    ///
    /// frame 2 the pointer move, the wheel turn and the typed word; 3 the click on the page and
    /// PageDown; 4 Ctrl+F, the find word and Enter; 5 Esc and F1; 6 Ctrl+L, a query typed onto the
    /// address and Enter; 9 the page the address bar's load landed on.
    fn run_input_probe(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        window_id: WindowId,
        rendered: usize,
    ) {
        use meow_shell::input_probe as probe;
        if rendered > probe::PROBE_LAST_FRAME {
            return;
        }
        let at = {
            let Some(view) = self.inner.windows.get(&window_id) else {
                return;
            };
            let size = view.window.surface_size();
            winit::dpi::PhysicalPosition::new(
                f64::from(size.width) / 2.0,
                f64::from(size.height) / 2.0,
            )
        };
        if let Some(view) = self.inner.windows.get(&window_id) {
            let doc = view.doc.inner();
            match rendered {
                3 => println!("{}", probe::probe_report(&doc)),
                4 => println!("{}", probe::page_down_report(&doc)),
                9 => println!(
                    "{}",
                    probe::address_report(
                        self.tabs.tab().nav.current().map(|url| url.as_str()),
                        &self.tabs.title()
                    )
                ),
                _ => {}
            }
        }
        match rendered {
            5 => println!("{}", probe::find_report(&self.find_title())),
            6 => println!("{}", probe::title_report(&self.tabs.title())),
            _ => {}
        }
        let events = match rendered {
            2 => probe::probe_events(at),
            3 => probe::page_click(at)
                .into_iter()
                .chain(probe::page_down())
                .collect(),
            4 => probe::find_keys(),
            5 => probe::escape().into_iter().chain(probe::f1()).collect(),
            6 => probe::address_keys(),
            _ => Vec::new(),
        };
        for event in events {
            self.window_event(event_loop, window_id, event);
        }
        if let Some(view) = self.inner.windows.get_mut(&window_id) {
            view.request_redraw();
        }
    }

    fn more_frames(&self) -> bool {
        self.target
            .is_some_and(|target| self.clock.frames.load(Ordering::Relaxed) < target as usize)
    }
}

impl ApplicationHandler for Shell {
    fn new_events(&mut self, event_loop: &dyn ActiveEventLoop, cause: StartCause) {
        self.inner.new_events(event_loop, cause);
    }

    fn resumed(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.inner.resumed(event_loop);
    }

    fn suspended(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.inner.suspended(event_loop);
    }

    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.inner.can_create_surfaces(event_loop);
    }

    fn destroy_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.inner.destroy_surfaces(event_loop);
    }

    fn proxy_wake_up(&mut self, event_loop: &dyn ActiveEventLoop) {
        // A load that finished on its worker is applied here, on the UI thread (D94).
        self.poll_load();
        // Navigations queued by `LinkNav`: load them here, not inside Blitz's click handler.
        // Filter by the document on screen before choosing the newest: a request from a document that
        // has since been replaced must not displace the live page's own click in the same batch (F2).
        let source = self.inner.windows.values().next().map(|view| view.doc.id());
        let request = match source {
            Some(source) => self.links.take_last_for(source),
            // No document on screen: drop what is queued, as taking the last one used to do.
            None => {
                self.links.take();
                None
            }
        };
        if let Some(window_id) = self.inner.windows.keys().next().copied() {
            self.show_notice(window_id);
        }
        if let Some(request) = request
            && let Some(window_id) = self.inner.windows.keys().next().copied()
        {
            // D81: a certificate page's two controls are the shell's own actions, and they act only
            // while that page is the document on screen. Anything else — including a page's own link
            // to the same address — is an ordinary navigation.
            // U1: a script's navigation (the one marked `Refuse`) does not cancel a load the user typed.
            if request.download == Download::Refuse && !page_may_navigate(self.typed_load_pending())
            {
                return self.dispatch_proxy(event_loop);
            }
            // F4's thread half: a page that keeps navigating to a server that never answers leaves one
            // fetch thread per wake alive until its fetch times out. At the cap the page's own
            // navigation is refused — a click, a typed address and a history move never are — and the
            // page on screen stays as it is. The notice re-arms once a slot comes back.
            if !loading::script_load_refused(&self.abandoned) {
                self.cap_noted = false;
            } else if request.download == Download::Refuse {
                self.note_abandoned_cap();
                return self.dispatch_proxy(event_loop);
            }
            // A form whose target is `_blank` goes behind the active tab, the way a `target=_blank`
            // link does. Its body, scheme rules and history mark are the in-place submit's; only the
            // destination changes, so this tab's document, URL and history stay as they were.
            if request.new_tab {
                if !Self::background_tab_fits(self.tabs.is_full()) {
                    self.set_title(window_id, &Self::tab_limit_message());
                    return self.dispatch_proxy(event_loop);
                }
                let post = request
                    .post
                    .as_ref()
                    .map(|(content_type, body)| (content_type.as_str(), body.as_slice()));
                // A `target=_blank` link travels this path too, and a link is not a form: only a
                // form's submission carries the page's `form-action` to its redirect hops.
                let policy = if request.form {
                    self.active_script_policy()
                } else {
                    None
                };
                let (nav, next) = self.tabs.tab().nav.open_form_next(
                    request.url.clone(),
                    post,
                    request.download,
                    policy.as_ref(),
                );
                match next {
                    Next::Page(page) => {
                        self.open_tab(window_id, nav, &page, None);
                        self.refresh_title(window_id);
                    }
                    Next::Load(load) => self.start_load(window_id, load, Some(nav), false),
                }
                return self.dispatch_proxy(event_loop);
            }
            let showing = self.showing_certificate();
            if let Some(control) = certificate_click(&request.url, showing.as_ref()) {
                self.remember_scroll(window_id);
                let next = match control {
                    meow_nav::CertControl::Continue => match showing {
                        Some(pending) => {
                            self.tabs.tab_mut().nav.certificate_continue_next(&pending)
                        }
                        None => return self.dispatch_proxy(event_loop),
                    },
                    // Nothing to go back to leaves the certificate page where it is.
                    meow_nav::CertControl::Back => match self.tabs.tab_mut().nav.back_next() {
                        Some(next) => next,
                        None => return self.dispatch_proxy(event_loop),
                    },
                };
                self.apply_next(window_id, next);
                return self.dispatch_proxy(event_loop);
            }
            self.remember_scroll(window_id);
            let replace = request.replace;
            let next = match request.post {
                // A form POST: the body was encoded when the submit was queued.
                Some((content_type, body)) => {
                    // The page the form was submitted from decides whether this POST is cross-site
                    // (S4); it is the active tab's page, the one the form was clicked in. Its
                    // `form-action` travels with the POST, so every redirect hop is judged too.
                    let doc_url = self
                        .tabs
                        .tab()
                        .nav
                        .current()
                        .map(ToString::to_string)
                        .unwrap_or_default();
                    let policy = self.active_script_policy();
                    self.tabs.tab().nav.submit_next(
                        &doc_url,
                        request.url,
                        &content_type,
                        &body,
                        request.download,
                        policy.as_ref(),
                    )
                }
                // A GET form: the submitting page's `form-action` travels on the load, so every
                // redirect hop is judged by it as a POST's hops are. A form submit loads even when
                // it names the page on screen, so it is decided before the fragment move.
                None if request.form => {
                    let policy = self.active_script_policy();
                    if replace {
                        self.tabs.tab_mut().nav.form_get_replace_next(
                            request.url,
                            request.download,
                            policy.as_ref(),
                        )
                    } else {
                        self.tabs.tab_mut().nav.form_get_next(
                            request.url,
                            request.download,
                            policy.as_ref(),
                        )
                    }
                }
                // A same-document fragment navigation — `location.hash = …`, or a fragment link that
                // reached the queue — moves the page on screen instead of loading it: no fetch, same
                // document. A marked request is such a move whatever URL it names; an unmarked one
                // only when it is this page's address with another fragment.
                None if self.fragment_navigation(window_id, &request.url, request.fragment) => {
                    return self.dispatch_proxy(event_loop);
                }
                // `location.replace` loads in the current entry's place; every other GET pushes.
                None if replace => self
                    .tabs
                    .tab_mut()
                    .nav
                    .replace_next(request.url, request.download),
                None => self
                    .tabs
                    .tab_mut()
                    .nav
                    .go_next(request.url, request.download),
            };
            self.apply_next(window_id, next);
        }
        self.dispatch_proxy(event_loop);
    }

    fn window_event(
        &mut self,
        event_loop: &dyn ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let redraw = matches!(&event, WindowEvent::RedrawRequested);
        if let Some(drag) = &mut self.tab_drag {
            match &event {
                WindowEvent::PointerMoved {
                    position,
                    primary: true,
                    ..
                } => {
                    drag.moved(kurbo::Point::new(position.x, position.y));
                    return;
                }
                WindowEvent::PointerLeft { primary: true, .. } => {
                    drag.cancel();
                    return;
                }
                WindowEvent::PointerButton {
                    state: ElementState::Released,
                    button: ButtonSource::Mouse(MouseButton::Left),
                    position,
                    ..
                } => {
                    let drag = self.tab_drag.take().unwrap();
                    if let Some((from, to)) =
                        drag.drop_at(kurbo::Point::new(position.x, position.y), self.tabs.len())
                    {
                        let previous_active = self.tabs.active();
                        self.tabs.reorder(from, to);
                        if to != self.tabs.active() {
                            self.switch_tab(window_id, to);
                        } else if from != to {
                            self.report_tabs();
                        }
                        if from != to || to != previous_active {
                            self.refresh_title(window_id);
                        }
                    }
                    return;
                }
                WindowEvent::Focused(false) => {
                    self.tab_drag = None;
                    self.swallow_release = true;
                }
                WindowEvent::KeyboardInput { event: key, .. } if key.state.is_pressed() => {
                    drag.cancel();
                }
                WindowEvent::SurfaceResized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    drag.cancel();
                }
                WindowEvent::PointerButton { .. }
                | WindowEvent::PointerMoved { .. }
                | WindowEvent::PointerEntered { .. }
                | WindowEvent::PointerLeft { .. }
                | WindowEvent::MouseWheel { .. } => return,
                _ => {}
            }
        }
        if let WindowEvent::PointerMoved { position, .. } = &event
            && self.address_selection.is_dragging()
            && self.address_drag(window_id, position.x)
        {
            return;
        }
        let mut dismissed = false;
        if let WindowEvent::PointerButton {
            state: ElementState::Pressed,
            button: ButtonSource::Mouse(mouse),
            position,
            ..
        } = &event
        {
            if *mouse == MouseButton::Left {
                let url = self
                    .inner
                    .windows
                    .get(&window_id)
                    .and_then(|view| {
                        let renderer = &view.renderer;
                        self.dropdown.hit(
                            &renderer.tabs,
                            renderer.state.scale,
                            renderer.width(),
                            position.x,
                            position.y,
                        )
                    })
                    .map(str::to_owned);
                if let Some(url) = url {
                    self.swallow_release = true;
                    self.open_address(window_id, &url);
                    return;
                }
            }
            dismissed = self.dropdown.dismiss();
            if dismissed {
                self.sync_address(window_id);
            }
        }
        // A left or middle press on the drawn tab strip is the strip's: it switches to a tab, closes
        // one (its close button, or a middle press), or opens one (the new-tab button), and neither the
        // press nor its release reaches the page under the strip.
        if let WindowEvent::PointerButton {
            state: ElementState::Pressed,
            button: ButtonSource::Mouse(mouse @ (MouseButton::Left | MouseButton::Middle)),
            position,
            ..
        } = &event
        {
            self.swallow_release = false;
            let button = if *mouse == MouseButton::Left {
                StripButton::Left
            } else {
                StripButton::Middle
            };
            // A left press in the address row focuses the field there; a left press on the page
            // while the address bar is open closes it and goes on to the page.
            if button == StripButton::Left {
                // The stop button (The loading bar has a stop button) does what Esc does.
                if self.stop_press(window_id, position.x, position.y) {
                    self.swallow_release = true;
                    return;
                }
                if self.address_press(window_id, position.x, position.y) {
                    self.swallow_release = true;
                    return;
                }
                let below = self.inner.windows.get(&window_id).is_some_and(|view| {
                    let renderer = &view.renderer;
                    position.y
                        >= address_row(&renderer.tabs, renderer.state.scale, renderer.width()).y1
                });
                if below && matches!(self.entry, Entry::Address(_)) {
                    self.entry = Entry::None;
                    self.address_selection = AddressSelection::default();
                    self.refresh_title(window_id);
                    self.sync_address(window_id);
                }
            }
            if let Some(action) = self.strip_press(window_id, position.x, position.y, button) {
                self.swallow_release = true;
                match action {
                    StripAction::Switch(_) => {
                        let renderer = &self.inner.windows[&window_id].renderer;
                        self.tab_drag = TabDrag::press(
                            &renderer.tabs,
                            renderer.state.scale,
                            renderer.width(),
                            kurbo::Point::new(position.x, position.y),
                        );
                        self.swallow_release = self.tab_drag.is_none();
                    }
                    StripAction::Close(i) => {
                        self.close_tab_at(window_id, i);
                    }
                    // The same cap Ctrl+T keeps.
                    StripAction::NewTab if self.tabs.is_full() => {
                        self.set_title(window_id, &Self::tab_limit_message());
                    }
                    StripAction::NewTab => self.new_tab(window_id, None),
                    StripAction::Nothing => {}
                }
                if self.quit {
                    self.inner.windows.remove(&window_id);
                    event_loop.exit();
                }
                return;
            }
        }
        if dismissed {
            if let WindowEvent::PointerButton {
                button: ButtonSource::Mouse(mouse),
                ..
            } = &event
            {
                self.dismissed_button = Some(*mouse);
            }
            return;
        }
        match &event {
            WindowEvent::Focused(false) if matches!(self.entry, Entry::Address(_)) => {
                self.entry = Entry::None;
                self.address_selection = AddressSelection::default();
                self.refresh_title(window_id);
                self.sync_address(window_id);
            }
            WindowEvent::PointerButton {
                state: ElementState::Released,
                button: ButtonSource::Mouse(button),
                ..
            } if self.dismissed_button == Some(*button) => {
                self.dismissed_button = None;
                return;
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::KeyboardInput { event: key, .. } => {
                // Released keys of ours (or any key while editing) must not reach the page either.
                let ours = if key.state.is_pressed() {
                    let text = key.text.as_deref();
                    let ours = self.key(window_id, key.physical_key, text);
                    self.sync_address(window_id);
                    if std::mem::take(&mut self.paste_wanted) {
                        // The same winit clipboard read blitz-shell makes for a text field's paste,
                        // but answered to the entry: blitz-shell would hand it to the page.
                        self.paste_serial = request_clipboard(event_loop);
                    }
                    if let Some(text) = self.copy_wanted.take() {
                        set_clipboard(event_loop, text);
                    }
                    if let PhysicalKey::Code(c) = key.physical_key
                        && ours
                    {
                        self.held_ours.insert(c);
                    }
                    ours
                } else {
                    let held = matches!(key.physical_key, PhysicalKey::Code(c) if self.held_ours.remove(&c));
                    held || self.entry.is_open()
                };
                if ours {
                    return;
                }
            }
            // The mouse side buttons move through history, as in other browsers. Only the press
            // acts; the release reaches the page like any event we did not handle.
            WindowEvent::PointerButton {
                state,
                button: ButtonSource::Mouse(button),
                ..
            } if *state == ElementState::Pressed && mouse_action(*button).is_some() => {
                self.remember_scroll(window_id);
                let next = match mouse_action(*button) {
                    Some(Action::Back) => self.tabs.tab_mut().nav.back_next(),
                    Some(Action::Forward) => self.tabs.tab_mut().nav.forward_next(),
                    _ => None,
                };
                if let Some(next) = next {
                    self.apply_next(window_id, next);
                    return;
                }
            }
            WindowEvent::PointerButton {
                state,
                button: ButtonSource::Mouse(button),
                ..
            } if matches!(button, MouseButton::Middle | MouseButton::Left) => {
                // Ctrl or middle opens any link in a background tab; a plain click only a
                // `target=_blank` one, which Blitz would otherwise follow in place. That link's
                // click is the page's first: its listeners run, and a listener that calls
                // `preventDefault` leaves the tab count alone — the background tab is the
                // navigation the click queues.
                let any = matches!(button, MouseButton::Middle) || self.mods.control_key();
                if *state == ElementState::Released {
                    if *button == MouseButton::Left {
                        self.address_selection.release();
                    }
                    if std::mem::take(&mut self.swallow_release) {
                        return;
                    }
                } else if let Some(url) = self.background_link(window_id, any) {
                    if any || !self.blank_link_click(window_id) {
                        self.open_background(window_id, url);
                    }
                    self.swallow_release = true;
                    self.refresh_title(window_id);
                    return;
                }
            }
            WindowEvent::DataTransferReceived { serial, value, .. }
                if self.paste_serial == Some(*serial) =>
            {
                match value.try_as_string() {
                    // Not all of it yet; another event brings it (blitz-shell waits the same way).
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                    result => {
                        self.paste_serial = None;
                        if let Ok(clip) = result {
                            self.paste_into_entry(window_id, &clip);
                        }
                    }
                }
                return;
            }
            WindowEvent::Ime(_) if self.entry.is_open() => return,
            _ => {}
        }
        self.inner.window_event(event_loop, window_id, event);
        if redraw && !self.check_present(event_loop) {
            return;
        }
        // blitz-shell resets the view's inset on a resize; the room for the strip and the address row
        // is given back here.
        self.apply_page_inset(window_id);
        self.open_file_prompt(window_id);
        if !self.titled && self.inner.windows.contains_key(&window_id) {
            self.titled = true;
            self.refresh_title(window_id);
        }
        self.show_notice(window_id);
        if self.quit {
            self.inner.windows.remove(&window_id);
            event_loop.exit();
            return;
        }

        if redraw {
            // D143: the redraw above laid the new document out, so a landed back/forward/reload can
            // now be scrolled to its entry's offset; the repaint at that offset is the next frame.
            if let Some(offset) = self.pending_scroll.take()
                && let Some(view) = self.inner.windows.get_mut(&window_id)
                && let Some(page) =
                    (&mut *view.doc as &mut dyn std::any::Any).downcast_mut::<PageDoc>()
            {
                page.scroll_to(offset);
                view.request_redraw();
            }
            // A fling blitz-dom animated in this frame moved the viewport without the shell: the page
            // hears it as a `scroll`, and what its listener changes is the next frame.
            if let Some(view) = self.inner.windows.get_mut(&window_id)
                && let Some(page) =
                    (&mut *view.doc as &mut dyn std::any::Any).downcast_mut::<PageDoc>()
                && page.report_scroll()
            {
                view.request_redraw();
            }
            if self.exit_owed {
                return;
            }
            let rendered = self.clock.frames.fetch_add(1, Ordering::Relaxed) + 1;
            if rendered == 1 {
                // Time to first paint: the count went 0 -> 1 above, after the inner `window_event`
                // painted this frame. Whole ms, and never 0, so `--frames` reports a number.
                let ms = self.clock.started.elapsed().as_millis().max(1) as u64;
                self.clock.first_ms.store(ms, Ordering::Relaxed);
            }
            if self.input_probe {
                self.run_input_probe(event_loop, window_id, rendered);
            }
            if self
                .target
                .is_some_and(|target| rendered >= target as usize)
            {
                if self.scripts_owed(window_id) {
                    self.exit_owed = true;
                    return;
                }
                // Drop the view (and its GPU surface) before the loop shuts down, as blitz-shell
                // does on a window close: dropping the surface afterwards segfaults on Wayland.
                self.inner.windows.remove(&window_id);
                event_loop.exit();
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        // F019: the scripts the builds left due run at the top of the turn — after the page painted,
        // before anything else this turn does — so the window shows the parsed page first and the
        // scripts land a frame later, with the title, tree and navigation they make.
        if let Some(window_id) = self.inner.windows.keys().next().copied() {
            self.run_due_scripts(window_id);
            if self.exit_owed && !self.scripts_owed(window_id) {
                self.inner.windows.remove(&window_id);
                event_loop.exit();
                return;
            }
        }
        self.inner.about_to_wait(event_loop);
        // A finished load may have woken us without a user event of its own (D94); collect it here too.
        self.poll_load();
        // batch-6 T3: a saved tab that has landed opens here, on the UI thread.
        if let Some(window_id) = self.inner.windows.keys().next().copied() {
            self.poll_restore(window_id);
        }

        // A meta refresh that has come due: the page's navigation, not the user's, so it goes through
        // the navigator's refresh path and may not save what it lands on (S11/B2).
        if let Some((due, _)) = &self.refresh
            && *due <= std::time::Instant::now()
            // U1: checked before the take, so a refresh held back by a typed load stays queued.
            && page_may_navigate(self.typed_load_pending())
            && let Some((_, url)) = self.refresh.take()
            && let Some(window_id) = self.inner.windows.keys().next().copied()
        {
            self.remember_scroll(window_id);
            // The landing of this load is an automatic refresh's: `show` extends the chain instead of
            // starting a new one.
            self.refresh_landing = true;
            let next = self.tabs.tab_mut().nav.follow_refresh_next(url);
            self.apply_next(window_id, next);
        }

        // D27: run the active page's due timers, then sleep until the next one (never a busy loop).
        let mut timers = None;
        if let Some(view) = self.inner.windows.values_mut().next()
            && let Some(page) = (&mut *view.doc as &mut dyn std::any::Any).downcast_mut::<PageDoc>()
        {
            let now = std::time::Instant::now();
            // A running glide takes this turn's sample and asks for the next frame; an idle page
            // asks for none (Smooth scrolling is the shell's).
            let glided = page.advance_scroll(now);
            let ticked = page.tick(now);
            let due = [page.next_timer(), page.next_scroll_frame(now)]
                .into_iter()
                .flatten()
                .min();
            timers = Some((glided || ticked, due));
        }
        let refresh_due = self.refresh.as_ref().map(|(t, _)| *t);
        if let Some(due) = refresh_due {
            let flow = match event_loop.control_flow() {
                ControlFlow::WaitUntil(t) => ControlFlow::WaitUntil(t.min(due)),
                _ => ControlFlow::WaitUntil(due),
            };
            event_loop.set_control_flow(flow);
        }
        if let Some((ran, due)) = timers {
            if ran && let Some(view) = self.inner.windows.values().next() {
                view.request_redraw();
            }
            if let Some(due) = due {
                // Merge with the deadline blitz-shell just set (animations).
                let flow = match event_loop.control_flow() {
                    ControlFlow::WaitUntil(t) => ControlFlow::WaitUntil(t.min(due)),
                    _ => ControlFlow::WaitUntil(due),
                };
                event_loop.set_control_flow(flow);
            }
        }

        // D57: the path Ctrl+Shift+S showed leaves the title after TITLE_HOLD. Waking exactly at the
        // deadline (merged with whatever blitz-shell already waits for) is what makes the revert
        // happen in a window that is otherwise idle.
        if let Some(until) = self.title_until {
            let now = Instant::now();
            if now >= until {
                self.title_until = None;
                if let Some(window_id) = self.inner.windows.keys().next().copied() {
                    self.refresh_title(window_id);
                }
            } else {
                let flow = match event_loop.control_flow() {
                    ControlFlow::WaitUntil(t) => ControlFlow::WaitUntil(t.min(until)),
                    _ => ControlFlow::WaitUntil(until),
                };
                event_loop.set_control_flow(flow);
            }
        }

        self.sync_chrome(event_loop);

        // A static document queues exactly one redraw (`View::resume`) and an animating one
        // re-arms itself, so neither reliably produces N. Ask for the next frame ourselves.
        if self.more_frames()
            && let Some(view) = self.inner.windows.values().next()
        {
            view.request_redraw();
        }
    }
}

/// Put `new` in the window's view and hand back the document it replaced. The viewport and shell
/// provider are carried over through a throwaway document, because `View::replace_document` reads
/// them from the document being replaced and drops it.
fn swap_doc(
    windows: &mut std::collections::HashMap<WindowId, blitz_shell::View<WindowRend>>,
    window_id: WindowId,
    new: Box<dyn Document>,
) -> Box<dyn Document> {
    let Some(view) = windows.get_mut(&window_id) else {
        return new;
    };
    let mut stand_in = build_document("", "", None);
    {
        let current = view.doc.inner();
        let mut inner = stand_in.inner_mut();
        inner.set_viewport(current.viewport().clone());
        inner.set_shell_provider(current.shell_provider.clone());
    }
    let old = std::mem::replace(&mut view.doc, Box::new(stand_in));
    view.replace_document(new, false);
    old
}

/// Put `text` on the clipboard as plain text, as blitz-shell does for a page's copy. A clipboard that
/// refuses it leaves the clipboard as it was; there is nothing else to do about it here.
fn set_clipboard(event_loop: &dyn ActiveEventLoop, text: String) {
    let data = DataTransferSendBuilder::new(text)
        .with_type(TypeHint::Plaintext, |text, _| Some(text.clone()))
        .build();
    let _ = event_loop.set_clipboard(data);
}

/// Ask winit for the clipboard as plain text, as blitz-shell does for a text field's paste; the text
/// comes back later as a `DataTransferReceived` with this serial.
fn request_clipboard(event_loop: &dyn ActiveEventLoop) -> Option<AsyncRequestSerial> {
    let id = event_loop.clipboard().ok().flatten()?;
    let serial = event_loop.fetch_data_transfer(id, &TypeHint::Plaintext);
    serial.ok()
}

#[cfg(test)]
mod tests {
    use super::{
        Entry, RefreshChain, Shell, bookmark_flash, entry_title, frames_shortfall,
        page_may_navigate, parse_args, start_graphics, undo_removed,
    };
    use meow_shell::nav::UrlEntry;

    #[test]
    fn a_short_refresh_ping_pong_is_dropped_but_a_timed_redirect_and_a_new_visit_run() {
        use std::time::Duration;
        // A tab's automatic-refresh chain: a typed page refreshes to B, and B back to A at 0 s.
        let mut chain = RefreshChain::default();
        assert!(
            chain.follow("https://b.test/", Duration::ZERO),
            "the first hop must run"
        );
        assert!(
            chain.follow("https://a.test/", Duration::ZERO),
            "the way back must run once"
        );
        assert!(
            !chain.follow("https://b.test/", Duration::ZERO),
            "A to B to A at 0 s is a ping-pong and must be dropped"
        );

        // A page's own slow rotation (a wait over the short cutoff) is left alone.
        chain.reset();
        assert!(chain.follow("https://b.test/", Duration::from_secs(5)));
        assert!(chain.follow("https://a.test/", Duration::from_secs(5)));
        assert!(
            chain.follow("https://b.test/", Duration::from_secs(5)),
            "a slow rotation is not a fetch loop"
        );

        // A navigation the user makes starts a new chain, so coming back to a page is not a loop.
        chain.reset();
        assert!(
            chain.follow("https://b.test/", Duration::ZERO),
            "a new visit starts the chain again"
        );
    }

    #[test]
    fn ctrl_f_then_ctrl_l_leaves_only_the_address_bar_open_and_typing_goes_there() {
        // N5: the two entries are one mode, so opening the address bar closes the find prompt
        // instead of leaving both open for the next `Type` to pick between.
        let mut entry = Entry::find();
        assert!(entry.is_open());
        entry = Entry::address(Some("https://a.test/".to_owned()));
        let address = match &mut entry {
            Entry::Address(address) => address,
            other => panic!("only the address bar is open: {other:?}"),
        };
        address.type_str("https://b.test/typed");
        assert_eq!(address.text, "https://b.test/typed");
        // Ctrl+F closes the address bar back: the query is the only entry left, and with no entry
        // the keys belong to the page.
        entry = Entry::find();
        assert!(matches!(entry, Entry::Find { .. }));
        assert!(!Entry::None.is_open());
    }

    #[test]
    fn a_full_tab_strip_refuses_a_background_tab() {
        assert!(!Shell::background_tab_fits(true));
        assert!(Shell::background_tab_fits(false));
    }

    #[test]
    fn a_page_navigation_waits_while_a_typed_load_is_pending() {
        assert!(!page_may_navigate(true));
        assert!(page_may_navigate(false));
    }

    fn parse(args: &[&str]) -> Option<(Option<String>, Option<u32>)> {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        parse_args(&args)
    }

    #[test]
    fn a_target_alone_has_no_frame_limit() {
        assert_eq!(
            parse(&["page.html"]),
            Some((Some("page.html".into()), None))
        );
    }

    #[test]
    fn frames_may_come_before_or_after_the_target() {
        let expected = Some((Some("page.html".into()), Some(3)));
        assert_eq!(parse(&["page.html", "--frames", "3"]), expected);
        assert_eq!(parse(&["--frames", "3", "page.html"]), expected);
    }

    #[test]
    fn no_target_is_the_start_page() {
        assert_eq!(parse(&[]), Some((None, None)));
        assert_eq!(parse(&["--frames", "3"]), Some((None, Some(3))));
    }

    #[test]
    fn an_unknown_flag_is_a_usage_error() {
        assert_eq!(parse(&["--bogus", "page.html"]), None);
        assert_eq!(parse(&["page.html", "--bogus"]), None);
    }

    #[test]
    fn a_missing_or_non_numeric_frame_count_is_a_usage_error() {
        assert_eq!(parse(&["page.html", "--frames"]), None);
        assert_eq!(parse(&["page.html", "--frames", "many"]), None);
    }

    #[test]
    fn zero_frames_is_a_usage_error() {
        assert_eq!(parse(&["page.html", "--frames", "0"]), None);
    }

    #[test]
    fn two_targets_are_a_usage_error() {
        assert_eq!(parse(&["one.html", "two.html"]), None);
    }

    #[test]
    fn the_adapter_probe_completes_rather_than_panicking_or_hanging() {
        // The probe selects through `initialize_adapter_from_env_or_default`, which panics when
        // `WGPU_ADAPTER_NAME` matches nothing — and a unit test installs no panic hook, so an
        // ambient `WGPU_ADAPTER_NAME` in a developer's shell would fail this suite for the wrong
        // reason. Clearing it here makes the test independent of the environment. `remove_var` is
        // `unsafe` in edition 2024 (a concurrent reader of the environment is a data race); no test
        // in this binary reads `WGPU_ADAPTER_NAME`, and this is the crate's only `unsafe`.
        unsafe {
            std::env::remove_var("WGPU_ADAPTER_NAME");
        }
        // Whether an adapter exists is a property of the machine, so the outcome is not
        // asserted. What this covers is that the probe runs to completion (its `block_on`) and
        // reports a missing adapter as a message rather than a panic.
        if let Err(message) = start_graphics() {
            assert!(
                message.starts_with("no usable wgpu adapter:"),
                "unexpected message: {message}"
            );
        }
    }

    #[test]
    fn a_frame_run_that_fell_short_is_a_failure_naming_the_shortfall() {
        assert_eq!(
            frames_shortfall(Some(5), 2),
            Some("meow-shell: rendered 2 of 5 frames".to_owned())
        );
    }

    #[test]
    fn a_frame_run_that_reached_its_target_is_not_a_shortfall() {
        assert_eq!(frames_shortfall(Some(2), 2), None);
        assert_eq!(frames_shortfall(Some(2), 3), None);
    }

    #[test]
    fn without_a_frame_limit_there_is_no_shortfall() {
        assert_eq!(frames_shortfall(None, 0), None);
    }

    /// The address bar's own line, never the tab's label: Ctrl+T opens the entry already seeded, and
    /// the start page's due scripts run once more before the first keystroke, so what the user saw
    /// must be what they type over.
    #[test]
    fn an_empty_address_entry_shows_its_own_title_not_the_tabs() {
        let address = UrlEntry::seed(String::new());
        let expected = address.title();
        assert_eq!(entry_title(&Entry::Address(address), "Start", ""), expected);
        assert_ne!(expected, "Start", "the seeded title is the tab label");
    }

    #[test]
    fn a_typed_address_entry_shows_its_own_title() {
        let address = UrlEntry::seed("https://example.test/".to_owned());
        let expected = address.title();
        assert_eq!(entry_title(&Entry::Address(address), "Start", ""), expected);
        assert!(expected.contains("https://example.test/"), "{expected}");
    }

    #[test]
    fn find_still_shows_the_find_title() {
        let entry = Entry::Find {
            query: UrlEntry::seed("needle".to_owned()),
            status: Some("find: needle (1/2)".to_owned()),
        };
        assert_eq!(
            entry_title(&entry, "Start", "find: needle (1/2)"),
            "find: needle (1/2)"
        );
    }

    /// The file prompt says what it wants in the title, with what has been typed so far, and an edit
    /// reaches its text (A file input asks the user for its files).
    #[test]
    fn the_file_prompt_titles_and_edits_its_path() {
        use blitz_traits::node_id::NodeId;
        use meow_shell::page::FilePrompt;
        let mut entry = Entry::File {
            prompt: FilePrompt {
                input: NodeId::from_u64(7),
                multiple: false,
            },
            doc: 1,
            path: UrlEntry::seed(String::new()),
        };
        assert!(entry.is_open());
        assert!(entry_title(&entry, "Start", "").starts_with("Choose a file: "));
        entry.edit(|path| path.paste("/tmp/a.txt"));
        let Entry::File { path, .. } = &entry else {
            unreachable!()
        };
        assert_eq!(path.text, "/tmp/a.txt");
        let many = Entry::File {
            prompt: FilePrompt {
                input: NodeId::from_u64(7),
                multiple: true,
            },
            doc: 1,
            path: UrlEntry::seed(String::new()),
        };
        assert!(entry_title(&many, "Start", "").contains("; between paths"));
    }

    #[test]
    fn no_entry_shows_the_tab_label() {
        assert_eq!(
            entry_title(&Entry::None, "Start — start", ""),
            "Start — start"
        );
    }

    /// A running page's due scripts call `refresh_title` again with the page's own label; while the
    /// address entry is open that label changes nothing on screen, so the entry's line is the answer
    /// before and after the scripts and the first keystroke lands in what the user read.
    #[test]
    fn a_running_page_cannot_take_the_title_from_an_open_entry() {
        let address = UrlEntry::seed(String::new());
        let expected = address.title();
        let entry = Entry::Address(address);
        assert_eq!(entry_title(&entry, "Start", ""), expected);
        assert_eq!(
            entry_title(&entry, "the page's scripted title", ""),
            expected
        );
    }

    /// Ctrl+D and Ctrl+Shift+B flash the state the page is left in for `TITLE_HOLD`; the words come
    /// from one place so the two keys cannot drift apart.
    #[test]
    fn both_bookmark_keys_flash_the_state_they_leave() {
        assert_eq!(bookmark_flash(true), "Bookmarked");
        assert_eq!(bookmark_flash(false), "Bookmark removed");
    }

    /// A throwaway data home for the store under the checkout's `target/tmp`, one per test.
    fn data_home(tag: &str) -> std::path::PathBuf {
        let target = std::env::current_exe()
            .expect("test binary path")
            .parent()
            .and_then(std::path::Path::parent)
            .and_then(std::path::Path::parent)
            .expect("the target directory")
            .to_path_buf();
        let dir = target
            .join("tmp")
            .join(format!("{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("test temp dir");
        dir
    }

    /// Ctrl+Shift+B's undo: a refused restore keeps the record so the key can try again once a
    /// bookmark is freed, and a restore that lands clears the slot.
    #[test]
    fn a_refused_undo_keeps_the_record_until_a_restore_lands() {
        use meow_shell::store::{BOOKMARKS_MAX, Entry, Store};
        let home = data_home("bookmark-undo-full");
        let file = home.join("meowrust").join("bookmarks.tsv");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let mut text = String::new();
        for i in 0..BOOKMARKS_MAX {
            text.push_str(&format!(
                "https://b{i}.test/\tB{i}\t{}\t0\n",
                1_700_000_000 + i
            ));
        }
        std::fs::write(&file, &text).unwrap();
        let store = Store::for_data_home(&home);
        let url = "https://old.test/".to_owned();
        let entry = Entry {
            url: url.clone(),
            title: "Old".to_owned(),
            time: "1700000001".to_owned(),
        };
        let mut slot = Some((url.clone(), entry.clone()));
        assert_eq!(
            undo_removed(&store, &mut slot, &url),
            "Cannot restore bookmark"
        );
        assert_eq!(
            slot,
            Some((url.clone(), entry)),
            "a refused restore dropped the undo record"
        );

        assert!(store.unbookmark("https://b0.test/").is_some());
        assert_eq!(undo_removed(&store, &mut slot, &url), "Bookmark restored");
        assert!(slot.is_none(), "a restore that landed kept the undo slot");
        assert!(store.is_bookmarked(&url));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A restore that lands clears the undo slot at once.
    #[test]
    fn a_restore_that_lands_clears_the_undo_slot() {
        use meow_shell::store::{Entry, Store};
        let home = data_home("bookmark-undo-room");
        let store = Store::for_data_home(&home);
        let url = "https://old.test/".to_owned();
        let entry = Entry {
            url: url.clone(),
            title: "Old".to_owned(),
            time: "1700000001".to_owned(),
        };
        let mut slot = Some((url.clone(), entry));
        assert_eq!(undo_removed(&store, &mut slot, &url), "Bookmark restored");
        assert!(slot.is_none(), "a restore that landed kept the undo slot");
        assert!(store.is_bookmarked(&url));
        let _ = std::fs::remove_dir_all(&home);
    }
}
