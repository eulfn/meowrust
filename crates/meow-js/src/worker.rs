//! Dedicated workers: `new Worker(url)` runs a same-origin script on a thread of its own, in a QuickJS
//! runtime of its own with no DOM, and the page and the worker reach each other only through messages.
//! A message crosses as JSON text, so it is a copy, as a structured clone is, but only what JSON keeps
//! survives the trip (no `Map`, `Date` or `Blob`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::time::{Duration, Instant};

use rquickjs::{CatchResultExt, Context, Ctx, Function, Object, Runtime};

/// How many workers one page may run at once: each is a thread and a runtime of its own.
pub(crate) const MAX_WORKERS: usize = 8;
/// Worker threads alive in the whole browser: a terminated worker's thread runs on while it waits on
/// the network (its script's load), so the per-page count alone let `new Worker(..).terminate()` in
/// a loop pile threads up.
const MAX_LIVE_WORKERS: usize = 2 * MAX_WORKERS;
static LIVE_WORKERS: AtomicUsize = AtomicUsize::new(0);
/// The largest message, as JSON text, either way.
pub(crate) const MAX_WORKER_MESSAGE: usize = 1 << 20;
/// Each worker's JS heap.
const WORKER_MEMORY: usize = 32 << 20;
/// How long one task in a worker (its script, one message, one timer) may run before it is cut off.
const WORKER_TASK_BUDGET: Duration = Duration::from_secs(2);
/// Messages waiting in either direction before the sender is told the queue is full.
const WORKER_QUEUE: usize = 64;
/// Timers one worker may hold at once.
const MAX_WORKER_TIMERS: usize = 1000;
/// `fetch()`es one worker may have in flight at once, as for a page: each is a thread holding a body.
const MAX_WORKER_FETCHES: usize = 16;
/// Worker fetch threads alive in the whole browser: a fetch thread runs on after its worker ended
/// (`terminate()`), so the per-worker count alone let terminated workers' fetches pile up.
const MAX_LIVE_WORKER_FETCHES: usize = 2 * MAX_WORKER_FETCHES;
static LIVE_WORKER_FETCHES: AtomicUsize = AtomicUsize::new(0);

/// What a worker's fetch thread sends back: a response, or the message its promise rejects with.
struct WorkerFetched {
    status: u16,
    headers: Vec<(String, String)>,
    final_url: String,
    redirected: bool,
    body: String,
    error: Option<String>,
}

/// A worker fetch in flight: the id its promise is keyed by, and the channel its answer comes on.
type PendingFetch = (f64, Receiver<WorkerFetched>);

/// Starts a worker's `fetch()` on a thread of its own, under the page's rules: the worker's own origin
/// only, `GET` or `POST`, the page's header checks. Answers the refusal, or the channel the answer
/// comes on.
fn start_fetch(
    doc_url: &str,
    policy: &meow_net::ScriptPolicy,
    script_url: &str,
    url: &str,
    method: &str,
    headers: &[String],
    body: Option<String>,
) -> Result<Receiver<WorkerFetched>, String> {
    let base = url::Url::parse(script_url).map_err(|_| "invalid url".to_owned())?;
    let target = base.join(url).map_err(|_| "invalid url".to_owned())?;
    if !crate::same_origin(&base, &target) {
        return Err("a worker can fetch only its own origin".to_owned());
    }
    if !policy.allows_connect(doc_url, target.as_str()) {
        return Err("refused by the page's Content-Security-Policy (connect-src)".to_owned());
    }
    let method = method.to_ascii_uppercase();
    if !matches!(method.as_str(), "GET" | "POST") {
        return Err(format!("fetch method {method} is not supported yet"));
    }
    if method == "GET" && body.is_some() {
        return Err("a GET fetch cannot carry a body".to_owned());
    }
    let pairs = crate::header_pairs(headers)?;
    let content_type = pairs
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .map_or_else(
            || crate::DEFAULT_FETCH_CONTENT_TYPE.to_owned(),
            |(_, v)| v.clone(),
        );
    let pairs: Vec<(String, String)> = pairs
        .into_iter()
        .filter(|(name, _)| !name.eq_ignore_ascii_case("content-type"))
        .collect();
    let live = crate::LiveSlot::take(&LIVE_WORKER_FETCHES, MAX_LIVE_WORKER_FETCHES).ok_or_else(
        || format!("too many worker fetches in flight in this browser (limit {MAX_LIVE_WORKER_FETCHES})"),
    )?;
    let (tx, rx) = sync_channel(1);
    let (doc, target) = (script_url.to_owned(), target.to_string());
    std::thread::Builder::new()
        .name("meow-worker-fetch".into())
        .spawn(move || {
            let _live = live;
            let headers: Vec<(&str, &str)> = pairs
                .iter()
                .map(|(n, v)| (n.as_str(), v.as_str()))
                .collect();
            let request = meow_net::PageRequest {
                url: &target,
                method: &method,
                headers: &headers,
                body: body
                    .as_deref()
                    .map(|b| (content_type.as_str(), b.as_bytes())),
                // The worker's own script is what `doc` names, and it never leaves its origin.
                referrer_policy: Default::default(),
            };
            let done = match meow_net::fetch_page(&doc, request) {
                Ok(r) => WorkerFetched {
                    status: r.status,
                    body: meow_net::decode(&r.body, r.charset.as_deref()).0,
                    headers: r.headers,
                    final_url: r.final_url,
                    redirected: r.redirected,
                    error: None,
                },
                Err(e) => WorkerFetched {
                    status: 0,
                    headers: Vec::new(),
                    final_url: String::new(),
                    redirected: false,
                    body: String::new(),
                    error: Some(e.to_string()),
                },
            };
            tx.send(done).ok();
        })
        .map_err(|e| format!("cannot start the fetch thread: {e}"))?;
    Ok(rx)
}

/// What the worker thread tells the page.
pub(crate) enum FromWorker {
    /// A `postMessage` from the worker, as JSON text.
    Message(String),
    /// An error the worker's script threw and nothing caught, or a script that could not be loaded.
    Error(String),
}

/// The page's end of one worker. Dropping it stops the worker: the thread's inbox disconnects, and
/// the stop flag cuts off whatever the worker is running.
pub(crate) struct WorkerHandle {
    pub(crate) id: f64,
    tx: SyncSender<String>,
    pub(crate) rx: Receiver<FromWorker>,
    stop: Arc<AtomicBool>,
}

impl WorkerHandle {
    /// Hands the worker a message; the reason when it cannot take one.
    pub(crate) fn post(&self, json: String) -> Result<(), String> {
        match self.tx.try_send(json) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err("the worker's message queue is full".to_owned()),
            // The worker has ended: a message to it is dropped, as a browser drops it.
            Err(TrySendError::Disconnected(_)) => Ok(()),
        }
    }
}

impl WorkerHandle {
    /// A worker with no thread whose outbox already holds `messages` messages, all sent before the
    /// page looks: what a worker that outran the page's polls leaves behind, without the race. Test
    /// seam for [`crate::Js::queue_worker_messages`].
    pub(crate) fn backlog(id: f64, messages: usize) -> WorkerHandle {
        let (tx, _inbox) = sync_channel::<String>(1);
        let (outbox, rx) = sync_channel::<FromWorker>(messages.max(1));
        for n in 0..messages {
            let _ = outbox.try_send(FromWorker::Message(n.to_string()));
        }
        WorkerHandle {
            id,
            tx,
            rx,
            stop: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Drop for WorkerHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Starts the worker at `script_url` for the page at `doc_url`: the script is fetched on the new thread,
/// as the page's own request, and run there.
pub(crate) fn spawn(
    id: f64,
    doc_url: String,
    script_url: String,
    policy: meow_net::ScriptPolicy,
) -> Result<WorkerHandle, String> {
    let live = crate::LiveSlot::take(&LIVE_WORKERS, MAX_LIVE_WORKERS).ok_or_else(|| {
        format!("too many workers running in this browser (limit {MAX_LIVE_WORKERS})")
    })?;
    let (tx, inbox) = sync_channel::<String>(WORKER_QUEUE);
    let (outbox, rx) = sync_channel::<FromWorker>(WORKER_QUEUE);
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::Builder::new()
        .name("meow-worker".into())
        .spawn(move || {
            let _live = live;
            run(&doc_url, &script_url, &policy, &inbox, &outbox, &flag);
        })
        .map_err(|e| format!("cannot start the worker thread: {e}"))?;
    Ok(WorkerHandle { id, tx, rx, stop })
}

/// Whether a response's content type is a JavaScript one, as a worker script's must be.
fn javascript_type(headers: &[(String, String)]) -> bool {
    headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .is_some_and(|(_, value)| {
            let essence = value
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            essence.ends_with("/javascript")
                || essence.ends_with("/ecmascript")
                || essence.ends_with("/x-javascript")
        })
}

/// Fetches a worker's script (or one it imports) as the page's own same-origin request, with every hop
/// judged by the page's `worker-src`.
fn load(doc_url: &str, url: &str, policy: &meow_net::ScriptPolicy) -> Result<String, String> {
    let request = meow_net::PageRequest {
        url,
        method: "GET",
        headers: &[],
        body: None,
        referrer_policy: policy.referrer(),
    };
    let response = meow_net::fetch_worker(doc_url, request, policy).map_err(|e| e.to_string())?;
    if !(200..300).contains(&response.status) {
        return Err(format!("{url}: status {}", response.status));
    }
    if !javascript_type(&response.headers) {
        return Err(format!("{url}: not served as JavaScript"));
    }
    Ok(meow_net::decode(&response.body, response.charset.as_deref()).0)
}

/// The text of a thrown value: its message, or what it converts to.
fn thrown(ctx: &Ctx<'_>, e: rquickjs::CaughtError<'_>) -> String {
    let _ = ctx;
    e.to_string().lines().next().unwrap_or("").trim().to_owned()
}

/// The worker thread: load the script, run it, then deliver messages and run timers until the page
/// lets go of the worker, the worker closes itself, or the stop flag is set.
fn run(
    doc_url: &str,
    script_url: &str,
    policy: &meow_net::ScriptPolicy,
    inbox: &Receiver<String>,
    outbox: &SyncSender<FromWorker>,
    stop: &Arc<AtomicBool>,
) {
    let source = match load(doc_url, script_url, policy) {
        Ok(source) => source,
        Err(why) => {
            outbox.send(FromWorker::Error(why)).ok();
            return;
        }
    };
    let Ok(rt) = Runtime::new() else { return };
    rt.set_memory_limit(WORKER_MEMORY);
    let deadline = Rc::new(Cell::new(Instant::now() + WORKER_TASK_BUDGET));
    let (d, s) = (deadline.clone(), stop.clone());
    rt.set_interrupt_handler(Some(Box::new(move || {
        s.load(Ordering::Relaxed) || Instant::now() > d.get()
    })));
    let Ok(ctx) = Context::full(&rt) else { return };
    let closed = Rc::new(Cell::new(false));
    // bounded: MAX_WORKER_FETCHES, refused past, and an entry leaves when its answer arrives.
    let fetches: Rc<RefCell<Vec<PendingFetch>>> = Rc::default();
    let t0 = Instant::now();
    let report = |why: String| {
        outbox.send(FromWorker::Error(why)).ok();
    };
    // One task: reset the budget, run it, then its promise jobs; an uncaught throw goes to the page.
    let task = |f: &dyn Fn(&Ctx<'_>) -> rquickjs::Result<f64>| -> Option<f64> {
        deadline.set(Instant::now() + WORKER_TASK_BUDGET);
        ctx.with(|ctx| {
            let out = match f(&ctx).catch(&ctx) {
                Ok(v) => Some(v),
                Err(e) => {
                    report(thrown(&ctx, e));
                    None
                }
            };
            if let Err(job) = ctx.drain_jobs() {
                let msg = job
                    .into_value(&ctx)
                    .ok()
                    .and_then(|v| v.get::<rquickjs::Coerced<String>>().ok())
                    .map_or_else(|| "a promise job failed".to_owned(), |c| c.0);
                report(msg);
            }
            out
        })
    };
    let installed = ctx.with(|ctx| -> rquickjs::Result<()> {
        let n = Object::new(ctx.clone())?;
        let out = outbox.clone();
        n.set(
            "post",
            Function::new(ctx.clone(), move |c: Ctx<'_>, json: String| {
                if json.len() > MAX_WORKER_MESSAGE {
                    return Err(rquickjs::Exception::throw_range(
                        &c,
                        "the message is over the 1 MiB limit",
                    ));
                }
                // Blocks while the page's queue is full; the page letting go ends the wait.
                out.send(FromWorker::Message(json)).ok();
                Ok(())
            })?,
        )?;
        let errs = outbox.clone();
        n.set(
            "report",
            Function::new(ctx.clone(), move |msg: String| {
                errs.send(FromWorker::Error(msg)).ok();
            })?,
        )?;
        let shut = closed.clone();
        n.set("close", Function::new(ctx.clone(), move || shut.set(true))?)?;
        n.set(
            "isClosed",
            Function::new(ctx.clone(), {
                let shut = closed.clone();
                move || shut.get()
            })?,
        )?;
        n.set(
            "now",
            Function::new(ctx.clone(), move || t0.elapsed().as_secs_f64() * 1000.0)?,
        )?;
        n.set(
            "log",
            Function::new(ctx.clone(), |level: String, msg: String| {
                crate::to_stderr(&format!("meow-js worker console: {level}: {msg}"));
            })?,
        )?;
        n.set("href", script_url)?;
        n.set("userAgent", meow_net::USER_AGENT)?;
        n.set("maxTimers", MAX_WORKER_TIMERS as f64)?;
        let (pending, base) = (fetches.clone(), script_url.to_owned());
        let (page, fetch_policy) = (doc_url.to_owned(), policy.clone());
        n.set(
            "fetchStart",
            Function::new(
                ctx.clone(),
                move |id: f64,
                      url: String,
                      method: String,
                      headers: Vec<String>,
                      body: Option<String>| {
                    if pending.borrow().len() >= MAX_WORKER_FETCHES {
                        return Some(format!(
                            "too many fetches in flight (limit {MAX_WORKER_FETCHES})"
                        ));
                    }
                    match start_fetch(&page, &fetch_policy, &base, &url, &method, &headers, body) {
                        Ok(rx) => {
                            pending.borrow_mut().push((id, rx));
                            None
                        }
                        Err(why) => Some(why),
                    }
                },
            )?,
        )?;
        let (doc, base, policy) = (doc_url.to_owned(), script_url.to_owned(), policy.clone());
        n.set(
            "importScript",
            Function::new(ctx.clone(), move |c: Ctx<'_>, url: String| {
                let target = url::Url::parse(&base).and_then(|b| b.join(&url));
                let Ok(target) = target else {
                    return Err(rquickjs::Exception::throw_syntax(&c, "invalid url"));
                };
                let origin = url::Url::parse(&doc).map(|d| d.origin());
                if origin.as_ref().ok() != Some(&target.origin()) {
                    return Err(rquickjs::Exception::throw_message(
                        &c,
                        "importScripts: only same-origin scripts can be imported",
                    ));
                }
                let source = load(&doc, target.as_str(), &policy)
                    .map_err(|why| rquickjs::Exception::throw_message(&c, &why))?;
                let mut opts = rquickjs::context::EvalOptions::default();
                opts.strict = false;
                opts.filename = Some(target.to_string());
                c.eval_with_options::<(), _>(source, opts)
            })?,
        )?;
        n.set("random", Function::new(ctx.clone(), super::random_bytes)?)?;
        let install_encoding_crypto: Function = ctx.eval(super::ENCODING_CRYPTO)?;
        let setup: Function = ctx.eval(WORKER_PRELUDE)?;
        let hooks: Object = setup.call((n, ctx.globals(), install_encoding_crypto))?;
        ctx.globals().set("__meowWorker", hooks)?;
        Ok(())
    });
    if installed.is_err() {
        report("the worker could not be set up".to_owned());
        return;
    }
    task(&|ctx| {
        let mut opts = rquickjs::context::EvalOptions::default();
        opts.strict = false;
        opts.filename = Some(script_url.to_owned());
        ctx.eval_with_options::<(), _>(source.as_str(), opts)?;
        Ok(0.0)
    });
    let hook = |name: &'static str, arg: Option<String>| {
        task(&|ctx| {
            let hooks: Object = ctx.globals().get("__meowWorker")?;
            let f: Function = hooks.get(name)?;
            match &arg {
                Some(a) => f.call((a.as_str(),)),
                None => f.call(()),
            }
        })
    };
    // Hands the worker each fetch answer that has arrived; answers how many are still out.
    let settle = || {
        let arrived: Vec<(f64, WorkerFetched)> = {
            let mut out = Vec::new();
            fetches.borrow_mut().retain(|(id, rx)| match rx.try_recv() {
                Ok(done) => {
                    out.push((*id, done));
                    false
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => true,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
            });
            out
        };
        for (id, done) in arrived {
            task(&|ctx| {
                let hooks: Object = ctx.globals().get("__meowWorker")?;
                let f: Function = hooks.get("fetchDone")?;
                let init = Object::new(ctx.clone())?;
                init.set("id", id)?;
                init.set("status", done.status)?;
                let flat: Vec<String> = done
                    .headers
                    .iter()
                    .flat_map(|(n, v)| [n.clone(), v.clone()])
                    .collect();
                init.set("headers", flat)?;
                init.set("url", done.final_url.as_str())?;
                init.set("redirected", done.redirected)?;
                match &done.error {
                    Some(e) => init.set("error", e.as_str())?,
                    None => init.set("body", done.body.as_str())?,
                }
                f.call((init,))
            });
        }
        fetches.borrow().len()
    };
    let mut wait = hook("tick", None).unwrap_or(-1.0);
    while !closed.get() && !stop.load(Ordering::Relaxed) {
        let mut timeout = if wait < 0.0 {
            Duration::from_secs(3600)
        } else {
            Duration::from_secs_f64(wait / 1000.0)
        };
        if !fetches.borrow().is_empty() {
            timeout = timeout.min(Duration::from_millis(5));
        }
        match inbox.recv_timeout(timeout) {
            Ok(json) => {
                hook("deliver", Some(json));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if closed.get() || stop.load(Ordering::Relaxed) {
            break;
        }
        settle();
        wait = hook("tick", None).unwrap_or(-1.0);
    }
}

/// The worker's global scope, over the natives `run` installs: `self`, `postMessage`, `onmessage` and
/// message listeners, `close`, `importScripts`, timers, `console`, `location` and `navigator`.
const WORKER_PRELUDE: &str = r#"(function (n, g, installEncodingCrypto) {
  "use strict";
  g.DOMException = class DOMException extends Error {
    constructor(message, name = "Error") {
      super(message);
      this.name = String(name);
    }
  };
  installEncodingCrypto(n, g, g.DOMException);
  const listeners = { message: [] };
  g.self = g;
  g.onmessage = null;
  g.addEventListener = (type, fn) => {
    const list = listeners[String(type)];
    if (list && typeof fn === "function" && list.indexOf(fn) < 0) list.push(fn);
  };
  g.removeEventListener = (type, fn) => {
    const list = listeners[String(type)];
    const i = list ? list.indexOf(fn) : -1;
    if (i >= 0) list.splice(i, 1);
  };
  g.postMessage = (data) => {
    if (n.isClosed()) return;
    const json = JSON.stringify({ v: data });
    n.post(json);
  };
  g.close = () => n.close();
  const errText = (e) => (e instanceof Error ? e.name + ": " + e.message : String(e));
  // A listener or timer that throws is reported to the page and does not stop the others.
  const call = (fn, self, args) => {
    try { fn.apply(self, args); } catch (e) { n.report(errText(e)); }
  };
  g.importScripts = (...urls) => { for (const url of urls) n.importScript(String(url)); };
  // bounded: maxTimers, refused past, and a timer leaves when it fires or is cleared.
  const timers = new Map();
  let seq = 0;
  const addTimer = (fn, ms, every, args) => {
    if (typeof fn !== "function") return 0;
    if (timers.size >= n.maxTimers) throw new RangeError("too many timers");
    const delay = Math.max(every ? 4 : 0, Number(ms) || 0);
    const id = ++seq;
    timers.set(id, { fn, args, due: n.now() + delay, every: every ? delay : 0 });
    return id;
  };
  g.setTimeout = (fn, ms, ...args) => addTimer(fn, ms, false, args);
  g.setInterval = (fn, ms, ...args) => addTimer(fn, ms, true, args);
  g.clearTimeout = g.clearInterval = (id) => { timers.delete(id); };
  g.queueMicrotask = (fn) => { Promise.resolve().then(fn); };
  const line = (level) => (...a) => n.log(level, a.map(String).join(" "));
  g.console = { log: line("log"), info: line("info"), warn: line("warn"), error: line("error"), debug: line("debug") };
  const href = n.href;
  g.location = { href, toString() { return href; } };
  // `fetch()` and XHR, under the page's rules (the worker's own origin, GET or POST); bodies are text.
  class Headers {
    constructor(init) {
      this._m = new Map();
      if (init instanceof Headers) init.forEach((v, k) => this.append(k, v));
      else if (Array.isArray(init)) for (const [k, v] of init) this.append(k, v);
      else if (init) for (const k of Object.keys(init)) this.append(k, init[k]);
    }
    append(k, v) {
      k = String(k).toLowerCase();
      this._m.set(k, this._m.has(k) ? this._m.get(k) + ", " + v : String(v));
    }
    set(k, v) { this._m.set(String(k).toLowerCase(), String(v)); }
    get(k) { const v = this._m.get(String(k).toLowerCase()); return v === undefined ? null : v; }
    has(k) { return this._m.has(String(k).toLowerCase()); }
    delete(k) { this._m.delete(String(k).toLowerCase()); }
    forEach(fn, self) { for (const [k, v] of this._m) fn.call(self, v, k, this); }
    entries() { return this._m.entries(); }
    [Symbol.iterator]() { return this._m.entries(); }
  }
  class Response {
    constructor(body, init) {
      const o = init || {};
      this.status = o.status === undefined ? 200 : Number(o.status);
      this.ok = this.status >= 200 && this.status < 300;
      this.statusText = o.statusText || "";
      this.headers = new Headers(o.headers);
      this.url = o.url || "";
      this.redirected = !!o.redirected;
      this._body = body == null ? "" : String(body);
    }
    get bodyUsed() { return this._body === null; }
    text() {
      if (this._body === null) return Promise.reject(new TypeError("body already used"));
      const t = this._body;
      this._body = null;
      return Promise.resolve(t);
    }
    json() { return this.text().then((t) => JSON.parse(t)); }
    clone() { return new Response(this._body, this); }
  }
  // bounded: the native's MAX_WORKER_FETCHES (16), refused past; an entry leaves when it settles.
  const fetches = new Map();
  let fetchSeq = 0;
  g.fetch = (input, init) => new Promise((resolve, reject) => {
    const o = init || {};
    const method = String(o.method == null ? "GET" : o.method).toUpperCase();
    const pairs = [];
    const h = o.headers instanceof Headers ? o.headers : new Headers(o.headers);
    h.forEach((v, k) => pairs.push(k, v));
    const id = ++fetchSeq;
    const refused = n.fetchStart(id, String(input), method, pairs, o.body == null ? undefined : String(o.body));
    if (refused != null) { reject(new TypeError(String(refused))); return; }
    fetches.set(id, { resolve, reject });
  });
  g.Headers = Headers;
  g.Response = Response;
  class XMLHttpRequest {
    constructor() {
      this.readyState = 0;
      this.status = 0;
      this.responseText = this.response = "";
      this.onload = this.onerror = this.onreadystatechange = this.onloadend = null;
      this._h = {};
    }
    _fire(type) { const f = this["on" + type]; if (typeof f === "function") call(f, this, [{ type, target: this }]); }
    open(method, url) { this._m = String(method); this._u = String(url); this.readyState = 1; this._fire("readystatechange"); }
    setRequestHeader(k, v) { this._h[k] = String(v); }
    getResponseHeader(k) { return this._r ? this._r.headers.get(k) : null; }
    send(body) {
      g.fetch(this._u, { method: this._m, headers: this._h, body: body == null ? undefined : body }).then(
        (r) => r.text().then((t) => {
          this._r = r;
          this.status = r.status;
          this.responseText = this.response = t;
          this.readyState = 4;
          this._fire("readystatechange");
          this._fire("load");
          this._fire("loadend");
        }),
        () => { this.readyState = 4; this._fire("readystatechange"); this._fire("error"); this._fire("loadend"); },
      );
    }
    abort() {}
  }
  g.XMLHttpRequest = XMLHttpRequest;
  g.navigator = { userAgent: n.userAgent, hardwareConcurrency: 1, onLine: true };
  return {
    fetchDone(init) {
      const p = fetches.get(init.id);
      if (!p) return 0;
      fetches.delete(init.id);
      if (init.error != null) p.reject(new TypeError(String(init.error)));
      else {
        const headers = [];
        for (let i = 0; i + 1 < init.headers.length; i += 2) headers.push([init.headers[i], init.headers[i + 1]]);
        p.resolve(new Response(init.body, { status: init.status, headers, url: init.url, redirected: init.redirected }));
      }
      return 0;
    },
    deliver(json) {
      const ev = { type: "message", data: JSON.parse(json).v, target: g, currentTarget: g };
      const fns = listeners.message.slice();
      if (typeof g.onmessage === "function") fns.unshift(g.onmessage);
      for (const fn of fns) call(fn, g, [ev]);
      return 0;
    },
    // Runs the timers due now, earliest first; answers the milliseconds to the next one, or -1.
    tick() {
      const now = n.now();
      const due = [...timers].filter(([, t]) => t.due <= now).sort((a, b) => a[1].due - b[1].due);
      for (const [id, t] of due) {
        if (!timers.has(id) || n.isClosed()) continue;
        if (t.every) t.due = now + t.every; else timers.delete(id);
        call(t.fn, g, t.args);
      }
      let next = -1;
      for (const t of timers.values()) if (next < 0 || t.due < next) next = t.due;
      return next < 0 ? -1 : Math.max(0, next - n.now());
    },
  };
})"#;
