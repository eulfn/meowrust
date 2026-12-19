//! Dedicated workers: `new Worker(url)` runs a same-origin script on a thread of its own, in a QuickJS
//! runtime of its own with no DOM, and the page and the worker reach each other only through messages.
//! A message crosses as JSON text, so it is a copy, as a structured clone is, but only what JSON keeps
//! survives the trip (no `Map`, `Date` or `Blob`).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::time::{Duration, Instant};

use rquickjs::{CatchResultExt, Context, Ctx, Function, Object, Runtime};

/// How many workers one page may run at once: each is a thread and a runtime of its own.
pub(crate) const MAX_WORKERS: usize = 8;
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

impl Drop for WorkerHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Starts the worker at `script_url` for the page at `doc_url`: the script is fetched on the new thread,
/// as the page's own request, and run there.
pub(crate) fn spawn(id: f64, doc_url: String, script_url: String) -> Result<WorkerHandle, String> {
    let (tx, inbox) = sync_channel::<String>(WORKER_QUEUE);
    let (outbox, rx) = sync_channel::<FromWorker>(WORKER_QUEUE);
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::Builder::new()
        .name("meow-worker".into())
        .spawn(move || run(&doc_url, &script_url, &inbox, &outbox, &flag))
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

/// Fetches a worker's script (or one it imports) as the page's own same-origin request.
fn load(doc_url: &str, url: &str) -> Result<String, String> {
    let request = meow_net::PageRequest {
        url,
        method: "GET",
        headers: &[],
        body: None,
    };
    let response = meow_net::fetch_page(doc_url, request).map_err(|e| e.to_string())?;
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
    inbox: &Receiver<String>,
    outbox: &SyncSender<FromWorker>,
    stop: &Arc<AtomicBool>,
) {
    let source = match load(doc_url, script_url) {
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
        let (doc, base) = (doc_url.to_owned(), script_url.to_owned());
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
                let source = load(&doc, target.as_str())
                    .map_err(|why| rquickjs::Exception::throw_message(&c, &why))?;
                let mut opts = rquickjs::context::EvalOptions::default();
                opts.strict = false;
                opts.filename = Some(target.to_string());
                c.eval_with_options::<(), _>(source, opts)
            })?,
        )?;
        let setup: Function = ctx.eval(WORKER_PRELUDE)?;
        let hooks: Object = setup.call((n, ctx.globals()))?;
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
    let mut wait = hook("tick", None).unwrap_or(-1.0);
    while !closed.get() && !stop.load(Ordering::Relaxed) {
        let timeout = if wait < 0.0 {
            Duration::from_secs(3600)
        } else {
            Duration::from_secs_f64(wait / 1000.0)
        };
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
        wait = hook("tick", None).unwrap_or(-1.0);
    }
}

/// The worker's global scope, over the natives `run` installs: `self`, `postMessage`, `onmessage` and
/// message listeners, `close`, `importScripts`, timers, `console`, `location` and `navigator`.
const WORKER_PRELUDE: &str = r#"(function (n, g) {
  "use strict";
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
  g.navigator = { userAgent: n.userAgent, hardwareConcurrency: 1, onLine: true };
  return {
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
