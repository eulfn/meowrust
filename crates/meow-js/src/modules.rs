//! JavaScript modules: `<script type="module">`, static `import` and `import()`.
//!
//! A module and everything it imports come from the page's own origin (a `file:` page reads its own
//! files): a cross-origin module would need CORS, which this build does not check, so it is refused,
//! as a cross-origin `fetch()` is. Bare specifiers (`import "react"`) need an import map, which this
//! build does not read. Before the page's scripts run, the static imports of its modules are found by a
//! light scan and fetched ahead, a level at a time and several at once, so linking a module graph does
//! not wait on one round trip per file on the page's own thread; anything the scan missed, and every
//! `import()`, is fetched when QuickJS asks, and that network time is not charged to the page's script
//! budget. A page may load at most [`MAX_MODULES`] modules and [`MAX_MODULE_BYTES`] of them.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::module::Declared;
use rquickjs::{Ctx, Error, Module};

/// Most modules one page may load, imports and `import()` included.
pub(crate) const MAX_MODULES: usize = 512;

/// Most bytes of module source one page may load.
pub(crate) const MAX_MODULE_BYTES: usize = 32 << 20;

/// One fetched module: its text and the size of the body it came from, or why it could not be had.
type Fetched = Result<(String, usize), String>;

/// Fetches the prefetch runs at once.
const PREFETCH_THREADS: usize = 6;

/// What the page's modules share with the engine: the page's address, the sources fetched ahead, and
/// what has been loaded so far against the caps.
#[derive(Default)]
pub(crate) struct ModuleState {
    pub(crate) page: Option<url::Url>,
    pub(crate) fetched: HashMap<String, Result<String, String>>,
    loaded: usize,
    bytes: usize,
}

pub(crate) type Modules = Rc<RefCell<ModuleState>>;

/// A fresh module state for the page at `page`.
pub(crate) fn for_page(page: Option<url::Url>) -> Modules {
    Rc::new(RefCell::new(ModuleState {
        page,
        ..ModuleState::default()
    }))
}

/// Whether a `<script>`'s type, as HTML computes it, is `module`.
pub(crate) fn is_module_type(ty: &str) -> bool {
    ty.eq_ignore_ascii_case("module")
}

/// `name` resolved against the module or script named `base`: an absolute URL as written, else a
/// path that starts with `/`, `./` or `../` against `base` (against the page when `base` is not a URL,
/// as a classic script's label is). Anything else is a bare specifier.
pub(crate) fn resolve(page: Option<&url::Url>, base: &str, name: &str) -> Result<url::Url, String> {
    if let Ok(url) = url::Url::parse(name) {
        return Ok(url);
    }
    if !(name.starts_with('/') || name.starts_with("./") || name.starts_with("../")) {
        return Err(format!(
            "the bare specifier '{name}' needs an import map, which this build does not read"
        ));
    }
    let from = url::Url::parse(base)
        .ok()
        .or_else(|| page.cloned())
        .ok_or("no base url")?;
    from.join(name)
        .map_err(|e| format!("cannot resolve '{name}': {e}"))
}

/// Whether the page may load a module from `url`: its own origin, or its own files for a `file:` page.
pub(crate) fn allowed(page: Option<&url::Url>, url: &url::Url) -> bool {
    match page {
        Some(page) if page.scheme() == "file" => url.scheme() == "file",
        Some(page) => super::same_origin(page, url),
        None => false,
    }
}

/// The specifiers of a module's static `import`/`export … from` statements, found by a scan that
/// does not parse: a string in a comment or a template may be listed too (it is only fetched ahead),
/// and one the scan misses is fetched when QuickJS asks for it.
pub(crate) fn static_imports(src: &str) -> Vec<String> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        // Only the bytes are looked at until a keyword matches, so `i` may sit inside a character;
        // the string is sliced at the keyword, which is ASCII and so on a character boundary.
        let at = &bytes[i..];
        if !(at.starts_with(b"import") || at.starts_with(b"export")) {
            i += 1;
            continue;
        }
        let rest = &src[i..];
        let keyword = 6;
        let word_start = i == 0 || !is_ident(bytes[i - 1]);
        let word_end = bytes.get(i + keyword).is_none_or(|&b| !is_ident(b));
        if !(word_start && word_end) {
            i += keyword;
            continue;
        }
        // Up to the end of the statement: the next `;`, or a quoted string that follows `from` or
        // stands right after `import`.
        let mut end = rest[keyword..]
            .find(';')
            .map_or(rest.len(), |e| e + keyword)
            .min(4096);
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let stmt = &rest[keyword..end];
        let trimmed = stmt.trim_start();
        if rest.starts_with("import") && trimmed.starts_with('(') {
            i += keyword;
            continue;
        }
        let quoted = if trimmed.starts_with(['"', '\'']) {
            Some(trimmed)
        } else {
            stmt.find("from").map(|f| stmt[f + 4..].trim_start())
        };
        if let Some(q) = quoted
            && let Some(open) = q.chars().next().filter(|c| *c == '"' || *c == '\'')
            && let Some(close) = q[1..].find(open)
        {
            out.push(q[1..1 + close].to_owned());
        }
        i += keyword;
    }
    out
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b == b'.'
}

/// Fetch ahead every module the page's module scripts import, level by level: `roots` are each
/// module's name and source. Results land in `state.fetched`; a fetch that fails is stored as its
/// error, so the loader reports it when the module is linked.
pub(crate) fn prefetch(state: &Modules, roots: &[(String, String)], deadline: Instant) {
    let page = state.borrow().page.clone();
    let mut seen: HashSet<String> = roots.iter().map(|(name, _)| name.clone()).collect();
    let mut level: Vec<String> = Vec::new();
    for (name, src) in roots {
        queue_imports(page.as_ref(), name, src, &mut seen, &mut level);
    }
    while !level.is_empty() && Instant::now() < deadline {
        let room = MAX_MODULES.saturating_sub(state.borrow().fetched.len());
        level.truncate(room);
        if level.is_empty() {
            break;
        }
        let results: Mutex<Vec<(String, Fetched)>> = Mutex::default();
        let cursor = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..PREFETCH_THREADS.min(level.len()) {
                let worker = || loop {
                    let at = cursor.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(url) = level.get(at) else { break };
                    if Instant::now() >= deadline {
                        break;
                    }
                    let got = super::fetch(page.as_ref(), url, None);
                    results
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push((url.clone(), got));
                };
                if std::thread::Builder::new()
                    .name("meow-module".into())
                    .spawn_scoped(scope, worker)
                    .is_err()
                {
                    break;
                }
            }
        });
        let mut next = Vec::new();
        let mut st = state.borrow_mut();
        for (url, got) in results.into_inner().unwrap_or_else(|e| e.into_inner()) {
            let got = got.map(|(text, size)| {
                st.bytes += size;
                text
            });
            if let Ok(src) = &got {
                queue_imports(page.as_ref(), &url, src, &mut seen, &mut next);
            }
            st.fetched.insert(url, got);
            if st.bytes >= MAX_MODULE_BYTES {
                next.clear();
                break;
            }
        }
        drop(st);
        level = next;
    }
}

/// Add the allowed imports of the module `name` that have not been seen to `out`.
fn queue_imports(
    page: Option<&url::Url>,
    name: &str,
    src: &str,
    seen: &mut HashSet<String>,
    out: &mut Vec<String>,
) {
    for spec in static_imports(src) {
        if let Ok(url) = resolve(page, name, &spec)
            && allowed(page, &url)
            && seen.insert(url.to_string())
        {
            out.push(url.to_string());
        }
    }
}

/// QuickJS's resolver for this page: [`resolve`], refusing what [`allowed`] refuses.
pub(crate) struct PageResolver {
    pub(crate) state: Modules,
}

impl Resolver for PageResolver {
    fn resolve<'js>(
        &mut self,
        _ctx: &Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        let page = self.state.borrow().page.clone();
        let url = resolve(page.as_ref(), base, name)
            .map_err(|why| Error::new_resolving_message(base, name, why))?;
        if !allowed(page.as_ref(), &url) {
            return Err(Error::new_resolving_message(
                base,
                name,
                format!("{url} is another origin, and cross-origin modules are not loaded"),
            ));
        }
        Ok(url.to_string())
    }
}

/// QuickJS's loader for this page: a source fetched ahead, else one fetched now. A fetch made now does
/// not count against the running script's deadline or the page's budget: `deadline` moves on by the
/// time it took, and `excluded` tells the engine's charge to leave that time out.
pub(crate) struct PageLoader {
    pub(crate) state: Modules,
    pub(crate) deadline: Rc<Cell<Instant>>,
    pub(crate) excluded: Rc<Cell<Duration>>,
}

impl Loader for PageLoader {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js, Declared>> {
        let ahead = self.state.borrow_mut().fetched.remove(name);
        let source = match ahead {
            Some(got) => got,
            None => {
                let page = self.state.borrow().page.clone();
                {
                    let st = self.state.borrow();
                    if st.loaded >= MAX_MODULES {
                        return Err(Error::new_loading_message(
                            name,
                            format!("over {MAX_MODULES} modules"),
                        ));
                    }
                    if st.bytes >= MAX_MODULE_BYTES {
                        return Err(Error::new_loading_message(
                            name,
                            format!("module sources over {} MiB", MAX_MODULE_BYTES >> 20),
                        ));
                    }
                }
                let started = Instant::now();
                let got = super::fetch(page.as_ref(), name, None);
                let took = started.elapsed();
                self.deadline.set(self.deadline.get() + took);
                self.excluded.set(self.excluded.get() + took);
                got.map(|(text, size)| {
                    self.state.borrow_mut().bytes += size;
                    text
                })
            }
        };
        self.state.borrow_mut().loaded += 1;
        let source = source.map_err(|why| Error::new_loading_message(name, why))?;
        Module::declare(ctx.clone(), name, source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scan_finds_static_imports_and_reexports_but_not_dynamic_ones() {
        let src = r#"// ünïcode ✓ before
            import a from './a.js'; import { b } from "./b.js";
            import './side.js'
            export { c } from '../c.js'; export * from "/d.js";
            const later = import('./dyn.js'); const importer = 1; myimport('./no.js');"#;
        assert_eq!(
            static_imports(src),
            ["./a.js", "./b.js", "./side.js", "../c.js", "/d.js"]
        );
    }

    #[test]
    fn specifiers_resolve_against_the_importer_and_bare_ones_are_refused() {
        let page = url::Url::parse("http://a.test/app/page.html").unwrap();
        let r = |base: &str, name: &str| resolve(Some(&page), base, name).map(|u| u.to_string());
        assert_eq!(
            r("http://a.test/app/lib/x.js", "./y.js").unwrap(),
            "http://a.test/app/lib/y.js"
        );
        assert_eq!(
            r("http://a.test/app/lib/x.js", "../z.js").unwrap(),
            "http://a.test/app/z.js"
        );
        assert_eq!(r("inline #2", "./w.js").unwrap(), "http://a.test/app/w.js");
        assert!(r("http://a.test/x.js", "react").is_err());
        assert!(allowed(
            Some(&page),
            &url::Url::parse("http://a.test/m.js").unwrap()
        ));
        assert!(!allowed(
            Some(&page),
            &url::Url::parse("http://b.test/m.js").unwrap()
        ));
    }
}
