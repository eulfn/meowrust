//! JavaScript for a document (M6, D25): one rquickjs Runtime+Context per document, a small DOM over
//! blitz-dom, and the page's `<script>`s run in order. A bad script is a logged error, never a panic or hang.
//!
//! Timers and events (a later task) belong on [`Js`]: it owns the Context and would be kept alive by the
//! caller instead of dropped at the end of [`run_document_scripts`], which is the only thing that changes.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use blitz_dom::{BaseDocument, DocumentConfig, LocalName, NodeId, QualName, ns};
use rquickjs::{CatchResultExt, Coerced, Context, Ctx, Error, Function, Object, Runtime};

/// Heap ceiling for one document's runtime; a script past it gets an "out of memory" exception.
pub const MEMORY_LIMIT: usize = 64 << 20;
/// Wall-clock budget for one script (and for the microtasks it queued); past it the script is interrupted.
pub const SCRIPT_BUDGET: Duration = Duration::from_secs(2);

const PRELUDE: &str = include_str!("prelude.js");

type Doc = Rc<RefCell<BaseDocument>>;

/// One document's JavaScript engine.
pub struct Js {
    // Field order matters: the context drops before the runtime.
    ctx: Context,
    _rt: Runtime,
    deadline: Rc<Cell<Instant>>,
}

impl Js {
    pub fn new(doc: Doc) -> Result<Js, String> {
        let rt = Runtime::new().map_err(|e| e.to_string())?;
        rt.set_memory_limit(MEMORY_LIMIT);
        let deadline = Rc::new(Cell::new(Instant::now() + SCRIPT_BUDGET));
        let d = deadline.clone();
        rt.set_interrupt_handler(Some(Box::new(move || Instant::now() > d.get())));
        let ctx = Context::full(&rt).map_err(|e| e.to_string())?;
        ctx.with(|ctx| install(&ctx, doc))
            .map_err(|e| e.to_string())?;
        Ok(Js {
            ctx,
            _rt: rt,
            deadline,
        })
    }

    /// Run one script, then its microtasks. The error is `meow-js: <label>:<line>: <message>`.
    pub fn eval(&self, label: &str, src: &str) -> Result<(), String> {
        self.deadline.set(Instant::now() + SCRIPT_BUDGET);
        let timed_out = || Instant::now() > self.deadline.get();
        self.ctx.with(|ctx| {
            let mut opts = rquickjs::context::EvalOptions::default();
            opts.strict = false;
            opts.filename = Some(label.to_owned());
            if let Err(e) = ctx.eval_with_options::<(), _>(src, opts).catch(&ctx) {
                return Err(describe(label, &e.to_string(), timed_out()));
            }
            if let Err(job) = ctx.drain_jobs() {
                let msg = job
                    .into_value(&ctx)
                    .map(|v| coerce(&v))
                    .unwrap_or_else(|e| e.to_string());
                return Err(describe(label, &msg, timed_out()));
            }
            Ok(())
        })
    }
}

fn coerce(v: &rquickjs::Value<'_>) -> String {
    let text = v.get::<Coerced<String>>().map(|c| c.0);
    let stack = v
        .as_object()
        .and_then(|o| o.get::<_, Coerced<String>>("stack").ok());
    match (text, stack) {
        (Ok(t), Some(s)) => format!("{t}\n{}", s.0),
        (Ok(t), None) => t,
        _ => "unprintable exception".into(),
    }
}

/// `msg` is "Name: message\n    at <eval> (label:LINE:COL)..." (rquickjs CaughtError's Display, or `coerce`).
fn describe(label: &str, msg: &str, timed_out: bool) -> String {
    let line = msg
        .split_once(&format!("({label}:"))
        .map(|(_, rest)| {
            rest.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
        })
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| "?".into());
    let first = msg.lines().next().unwrap_or("").trim();
    let note = if timed_out {
        " (script budget exceeded)"
    } else {
        ""
    };
    format!("meow-js: {label}:{line}: {first}{note}")
}

fn throw<T>(ctx: &Ctx<'_>, msg: &str) -> rquickjs::Result<T> {
    Err(rquickjs::Exception::throw_message(ctx, msg))
}

fn qn(name: &str) -> QualName {
    QualName::new(None, ns!(), LocalName::from(name))
}

/// A live element, or a JS exception: the id may be stale (its node was dropped from the document).
fn element(ctx: &Ctx<'_>, d: &BaseDocument, id: f64) -> rquickjs::Result<NodeId> {
    // Ids cross as f64 (exact below 2^53); NodeId is versioned, so a dropped node never resolves.
    match d.get_node(NodeId::from_u64(id as u64)) {
        Some(n) if n.is_element() => Ok(n.id),
        _ => throw(ctx, "stale or invalid node handle"),
    }
}

fn install<'js>(ctx: &Ctx<'js>, doc: Doc) -> rquickjs::Result<()> {
    let n = Object::new(ctx.clone())?;
    macro_rules! native {
        ($name:literal, |$c:ident, $d:ident $(, $a:ident : $t:ty)*| $body:expr) => {{
            let doc = doc.clone();
            n.set(
                $name,
                Function::new(ctx.clone(), move |$c: Ctx<'js> $(, $a: $t)*| {
                    let $d = &mut *doc.borrow_mut();
                    // The closure types the body as an rquickjs Result so bodies can use `?` and `return`.
                    #[allow(clippy::redundant_closure_call)]
                    let r: rquickjs::Result<_> = (|| $body)();
                    r
                })?,
            )?;
        }};
    }
    native!("byId", |_c, d, id: String| Ok::<_, Error>(
        d.get_element_by_id(&id).map(|i| i.as_u64() as f64)
    ));
    native!("query", |c, d, s: String| match d.query_selector(&s) {
        Ok(r) => Ok(r.map(|i| i.as_u64() as f64)),
        Err(_) => throw(&c, "invalid selector"),
    });
    native!(
        "queryAll",
        |c, d, s: String| match d.query_selector_all(&s) {
            Ok(r) => Ok(r.iter().map(|&i| i.as_u64() as f64).collect::<Vec<_>>()),
            Err(_) => throw(&c, "invalid selector"),
        }
    );
    native!("create", |c, d, tag: String| {
        let tag = tag.to_ascii_lowercase();
        if tag.is_empty()
            || !tag
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
        {
            return throw(&c, "invalid tag name");
        }
        let name = QualName::new(None, ns!(html), LocalName::from(tag.as_str()));
        Ok(d.mutate().create_element(name, vec![]).as_u64() as f64)
    });
    native!("tag", |c, d, id: f64| {
        let id = element(&c, d, id)?;
        Ok(d.get_node(id)
            .and_then(|n| n.element_data())
            .map(|e| e.name.local.to_string())
            .unwrap_or_default())
    });
    native!("getText", |c, d, id: f64| {
        let id = element(&c, d, id)?;
        Ok(d.get_node(id).map(|n| n.text_content()).unwrap_or_default())
    });
    native!("setText", |c, d, id: f64, s: String| {
        let id = element(&c, d, id)?;
        let mut m = d.mutate();
        m.remove_and_drop_all_children(id);
        if !s.is_empty() {
            let t = m.create_text_node(&s);
            m.append_children(id, &[t]);
        }
        Ok(())
    });
    native!("setHtml", |c, d, id: f64, s: String| {
        let id = element(&c, d, id)?;
        d.mutate().set_inner_html(id, &s);
        Ok(())
    });
    native!("getAttr", |c, d, id: f64, name: String| {
        let id = element(&c, d, id)?;
        Ok(d.get_node(id)
            .and_then(|n| n.attr(LocalName::from(name.to_ascii_lowercase().as_str())))
            .map(str::to_owned))
    });
    native!("setAttr", |c, d, id: f64, name: String, v: String| {
        let id = element(&c, d, id)?;
        d.mutate()
            .set_attribute(id, qn(&name.to_ascii_lowercase()), &v);
        Ok(())
    });
    native!("setStyle", |c, d, id: f64, prop: String, v: String| {
        let id = element(&c, d, id)?;
        d.mutate().set_style_property(id, &prop, &v);
        Ok(())
    });
    native!("append", |c, d, parent: f64, child: f64| {
        let (p, ch) = (element(&c, d, parent)?, element(&c, d, child)?);
        // A node cannot go inside itself or its own descendants.
        let mut up = Some(p);
        while let Some(a) = up {
            if a == ch {
                return throw(&c, "cannot append a node into itself");
            }
            up = d.get_node(a).and_then(|n| n.parent);
        }
        let mut m = d.mutate();
        m.remove_node(ch);
        m.append_children(p, &[ch]);
        Ok(())
    });
    native!("remove", |c, d, parent: f64, child: f64| {
        let (p, ch) = (element(&c, d, parent)?, element(&c, d, child)?);
        if d.get_node(ch).and_then(|n| n.parent) != Some(p) {
            return throw(&c, "node is not a child of this element");
        }
        d.mutate().remove_node(ch);
        Ok(())
    });
    native!("getTitle", |_c, d| Ok::<_, Error>(
        d.find_title_node()
            .map(|n| n.text_content().trim().to_owned())
            .unwrap_or_default()
    ));
    native!("setTitle", |_c, d, s: String| {
        // shortcut: a page with no <title> ignores the assignment; create one in <head> when it matters.
        if let Some(id) = d.find_title_node().map(|n| n.id) {
            let mut m = d.mutate();
            m.remove_and_drop_all_children(id);
            let t = m.create_text_node(&s);
            m.append_children(id, &[t]);
        }
        Ok::<_, Error>(())
    });
    n.set(
        "log",
        Function::new(ctx.clone(), |level: String, msg: String| {
            eprintln!("meow-js console: {level}: {msg}");
        })?,
    )?;
    let prelude: Function = ctx.eval(PRELUDE)?;
    prelude.call::<_, ()>((n, ctx.globals()))
}

/// A `<script>` we run: how it is named in logs and its source (or why it could not be read).
struct Script {
    label: String,
    source: Result<String, String>,
}

fn collect(doc: &BaseDocument, base: Option<&str>) -> Vec<Script> {
    let Ok(ids) = doc.query_selector_all("script") else {
        return vec![];
    };
    let base = base.and_then(|b| url::Url::parse(b).ok());
    let mut out = vec![];
    for (i, id) in ids.into_iter().enumerate() {
        let Some(node) = doc.get_node(id) else {
            continue;
        };
        let ty = node
            .attr(LocalName::from("type"))
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        // shortcut: classic scripts only; modules and data blocks (json, templates) are skipped.
        if !matches!(
            ty.as_str(),
            "" | "text/javascript" | "application/javascript"
        ) {
            continue;
        }
        out.push(match node.attr(LocalName::from("src")) {
            None => Script {
                label: format!("inline #{}", i + 1),
                source: Ok(node.text_content()),
            },
            Some(src) => Script {
                label: src.to_owned(),
                source: fetch(base.as_ref(), src),
            },
        });
    }
    out
}

/// A script's text through meow-net (same body cap). A local file is only readable from a local page.
fn fetch(base: Option<&url::Url>, src: &str) -> Result<String, String> {
    let base = base.ok_or("no base url")?;
    let url = base.join(src).map_err(|e| e.to_string())?;
    let bytes = match url.scheme() {
        "http" | "https" => meow_net::fetch(url.as_str()),
        "file" if base.scheme() == "file" => {
            let path = url
                .to_file_path()
                .map_err(|()| "bad file url".to_string())?;
            meow_net::read_file(&path.to_string_lossy())
        }
        s => return Err(format!("{s} scripts are not loaded from this page")),
    }
    .map_err(|e| e.to_string())?;
    Ok(meow_net::decode(&bytes, None).0)
}

/// Run every classic `<script>` of `doc` in document order against a fresh engine. Errors are printed to
/// stderr and returned (one `meow-js: <file/inline #n>:<line>: <message>` each); the page still shows.
pub fn run_document_scripts(doc: &mut BaseDocument, base: Option<&str>) -> Vec<String> {
    let scripts = collect(doc, base);
    if scripts.is_empty() {
        return vec![];
    }
    // The bindings need the document for as long as the engine lives, and a `&mut` cannot be 'static, so it
    // is moved into an Rc for the run and swapped back. The placeholder is only held meanwhile.
    let shared: Doc = Rc::new(RefCell::new(std::mem::replace(
        doc,
        BaseDocument::new(DocumentConfig::default()),
    )));
    let mut errors = vec![];
    match Js::new(shared.clone()) {
        Err(e) => errors.push(format!("meow-js: cannot start: {e}")),
        Ok(js) => {
            for s in scripts {
                let r = s
                    .source
                    .map_err(|e| format!("meow-js: {}:0: {e}", s.label))
                    .and_then(|src| js.eval(&s.label, &src));
                errors.extend(r.err());
            }
        }
    }
    std::mem::swap(doc, &mut *shared.borrow_mut());
    for e in &errors {
        eprintln!("{e}");
    }
    errors
}
