//! JavaScript modules: `<script type="module">`, static `import` and `import()`.
//!
//! A module and everything it imports come from the page's own origin (a `file:` page reads its own
//! files). A module on another origin is fetched as a CORS request — the page's `Origin`, no cookies
//! on any hop — and runs only when the answer allows this page (`Access-Control-Allow-Origin` `*` or
//! the page's origin); a missing answer is a refusal, not a module. A `data:` URL is the page's own
//! body carried in the import: it has no origin to reach, so it loads when it names a JavaScript
//! type, held to the page's `script-src` as a classic `data:` script is. One inline import map can
//! resolve specifiers before any module starts; a bare specifier the map does not name is refused.
//! Before the page's scripts run, the static imports of its modules are found by a light scan and
//! fetched ahead, a level at a time and several at once, so linking a module graph does not wait on
//! one round trip per file on the page's own thread; the prefetch stops waiting at its deadline even
//! while a fetch is still out. Anything it did not bring, and every `import()`, is fetched when
//! QuickJS asks, and the page's thread waits for it only within the running script's budget, which
//! that wait is charged to. A page may load at most [`MAX_MODULES`] modules and [`MAX_MODULE_BYTES`]
//! of them.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel, sync_channel};
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::Instant;

use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::module::Declared;
use rquickjs::{Ctx, Error, Module};

/// Most modules one page may load, imports and `import()` included.
pub(crate) const MAX_MODULES: usize = 512;

/// Most bytes of module source one page may load.
pub(crate) const MAX_MODULE_BYTES: usize = 32 << 20;

/// Most entries one page's import map may hold: each specifier in `imports`, and each scope with its
/// specifiers. Every specifier resolved scans the whole map, so an unbounded map is a hang a page can
/// hand the one thread every tab shares; a map past the cap is ignored whole.
pub(crate) const MAX_IMPORT_MAP_ENTRIES: usize = 1024;

/// The most of a specifier or importing name a module error names: QuickJS builds a resolve or load
/// error in a 256-byte buffer (`char buf[256]` in `quickjs.c`), so a longer specifier — the 13 kB
/// `data:` URLs pages import — would push the reason after it past the cut (The module error names a
/// short specifier and the reason). A longer name is shown as this many bytes, `…` and its byte
/// count, which leaves the reason inside the buffer with both names shortened.
const MESSAGE_NAME_BYTES: usize = 64;

/// `name` as a module error names it: unchanged when it fits in [`MESSAGE_NAME_BYTES`] bytes, else
/// its first [`MESSAGE_NAME_BYTES`] bytes, `…` and its full byte count.
fn message_name(name: &str) -> String {
    if name.len() <= MESSAGE_NAME_BYTES {
        return name.to_owned();
    }
    let mut end = MESSAGE_NAME_BYTES;
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}… ({} bytes)", &name[..end], name.len())
}

thread_local! {
    /// The body cap a `data:` module is read under: [`meow_net::MAX_BODY_BYTES`], or the value a test
    /// set through [`with_data_module_cap`](crate::with_data_module_cap).
    pub(crate) static BODY_CAP: Cell<Option<usize>> = const { Cell::new(None) };
}

/// The cap one module body is read under: the cap a fetched module's response is read under, or the
/// cap a test set. [`prefetch`] and [`PageLoader`] read it where they start a fetch, so a test's
/// value reaches the threads they start.
fn body_cap() -> usize {
    BODY_CAP.with(Cell::get).unwrap_or(meow_net::MAX_BODY_BYTES)
}

/// One fetched module: its text and the size of the body it came from, or why it could not be had.
type Fetched = Result<(String, usize), String>;

/// Fetches the prefetch runs at once.
const PREFETCH_THREADS: usize = 6;

/// Most module fetch threads alive in the whole browser: the page's thread stops waiting for a fetch
/// at its deadline, and the fetch then ends on its own thread within the network timeout, so a page
/// that imports in a loop (or reloads itself) would otherwise pile threads up.
const MAX_LIVE_MODULE_FETCHES: usize = 16;

/// Most of those threads one site may hold across tabs and reloads.
const MAX_SITE_MODULE_FETCHES: usize = MAX_LIVE_MODULE_FETCHES / 2;

/// Module fetch threads alive now, in every page.
static LIVE_MODULE_FETCHES: AtomicUsize = AtomicUsize::new(0);

/// One thread of a site's share of the module fetch threads: the thread owns its slot and drops it
/// when it ends, so the site's count follows the threads that are really alive.
struct SiteSlot(Arc<AtomicUsize>);

impl SiteSlot {
    fn take(live: &Arc<AtomicUsize>) -> Option<Self> {
        live.try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            (n < MAX_SITE_MODULE_FETCHES).then_some(n + 1)
        })
        .ok()
        .map(|_| SiteSlot(live.clone()))
    }
}

impl Drop for SiteSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// What the page's modules share with the engine: the page's address, the sources fetched ahead, and
/// what has been loaded so far against the caps.
#[derive(Default)]
pub(crate) struct ModuleState {
    pub(crate) page: Option<url::Url>,
    /// The page's `Content-Security-Policy`, which every import is held to (the engine's own, set
    /// once the response's policy is known).
    policy: Rc<RefCell<meow_net::ScriptPolicy>>,
    pub(crate) fetched: HashMap<String, Result<String, String>>,
    pub(crate) import_map_seen: bool,
    pub(crate) started: bool,
    pub(crate) import_map: ImportMap,
    loaded: usize,
    bytes: usize,
    /// The site's module fetch threads alive now, bounded by [`MAX_SITE_MODULE_FETCHES`].
    live: Arc<AtomicUsize>,
}

pub(crate) type Modules = Rc<RefCell<ModuleState>>;

/// Workers keep the counter alive after navigation. Forget idle sites on the next page load.
fn site_fetches(page: Option<&url::Url>) -> Arc<AtomicUsize> {
    static SITES: LazyLock<Mutex<HashMap<String, Weak<AtomicUsize>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let Some(url) = page.filter(|url| url.has_host()) else {
        return Arc::default();
    };
    let site = meow_net::site_of(url.as_str());
    let mut sites = SITES.lock().unwrap_or_else(|err| err.into_inner());
    sites.retain(|_, count| count.strong_count() > 0);
    if let Some(count) = sites.get(&site).and_then(Weak::upgrade) {
        return count;
    }
    let count = Arc::default();
    sites.insert(site, Arc::downgrade(&count));
    count
}

/// A fresh module state for the page at `page`.
pub(crate) fn for_page(
    page: Option<url::Url>,
    policy: Rc<RefCell<meow_net::ScriptPolicy>>,
) -> Modules {
    Rc::new(RefCell::new(ModuleState {
        live: site_fetches(page.as_ref()),
        page,
        policy,
        ..ModuleState::default()
    }))
}

/// Whether a `<script>`'s type, as HTML computes it, is `module`.
pub(crate) fn is_module_type(ty: &str) -> bool {
    ty.eq_ignore_ascii_case("module")
}

type SpecifierMap = Vec<(String, Option<url::Url>)>;

#[derive(Default)]
pub(crate) struct ImportMap {
    imports: SpecifierMap,
    scopes: Vec<(url::Url, SpecifierMap)>,
}

impl ImportMap {
    pub(crate) fn parse(ctx: &Ctx<'_>, base: &url::Url, text: &str) -> rquickjs::Result<Self> {
        let mut map = Self::default();
        let mut count = 0;
        for entry in json_object(ctx.json_parse(text)?)?.props::<String, rquickjs::Value>() {
            let (key, value) = entry?;
            match key.as_str() {
                "imports" => map.imports = specifier_map(base, value, &mut count)?,
                "scopes" => {
                    for scope in json_object(value)?.props::<String, rquickjs::Value>() {
                        let (prefix, entries) = scope?;
                        count += 1;
                        if count > MAX_IMPORT_MAP_ENTRIES {
                            return Err(import_map_over_cap());
                        }
                        if let Ok(prefix) = base.join(&prefix) {
                            map.scopes
                                .push((prefix, specifier_map(base, entries, &mut count)?));
                        }
                    }
                    map.scopes
                        .sort_by_key(|(prefix, _)| std::cmp::Reverse(prefix.as_str().len()));
                }
                _ => {}
            }
        }
        Ok(map)
    }

    fn resolve(&self, referrer: Option<&url::Url>, name: &str) -> Option<Result<url::Url, String>> {
        self.scopes
            .iter()
            .filter(|(scope, _)| {
                referrer.is_some_and(|url| {
                    scope == url
                        || (scope.as_str().ends_with('/')
                            && url.as_str().starts_with(scope.as_str()))
                })
            })
            .find_map(|(_, entries)| mapped_url(entries, name))
            .or_else(|| mapped_url(&self.imports, name))
    }
}

fn json_object(value: rquickjs::Value<'_>) -> rquickjs::Result<rquickjs::Object<'_>> {
    value
        .into_object()
        .filter(|object| !object.is_array())
        .ok_or_else(|| Error::new_from_js("JSON value", "import map object"))
}

fn import_map_over_cap() -> Error {
    Error::new_from_js("JSON value", "import map over 1024 entries")
}

fn specifier_map(
    base: &url::Url,
    value: rquickjs::Value<'_>,
    count: &mut usize,
) -> rquickjs::Result<SpecifierMap> {
    let mut entries = HashMap::new();
    for entry in json_object(value)?.props::<String, rquickjs::Value>() {
        let (key, value) = entry?;
        *count += 1;
        if *count > MAX_IMPORT_MAP_ENTRIES {
            return Err(import_map_over_cap());
        }
        if key.is_empty() {
            continue;
        }
        let key = match url_like(Some(base), &key) {
            Some(Ok(url)) => url.to_string(),
            _ => key,
        };
        let target = value
            .as_string()
            .and_then(|s| s.to_string().ok())
            .and_then(|s| url_like(Some(base), &s))
            .and_then(Result::ok)
            .filter(|url| !key.ends_with('/') || url.as_str().ends_with('/'));
        entries.insert(key, target);
    }
    let mut entries: SpecifierMap = entries.into_iter().collect();
    entries.sort_by_key(|(key, _)| std::cmp::Reverse(key.len()));
    Ok(entries)
}

fn mapped_url(entries: &SpecifierMap, name: &str) -> Option<Result<url::Url, String>> {
    entries.iter().find_map(|(key, target)| {
        let suffix = name.strip_prefix(key)?;
        if !suffix.is_empty() && !key.ends_with('/') {
            return None;
        }
        Some(
            target
                .as_ref()
                .and_then(|url| {
                    if suffix.is_empty() {
                        return Some(url.clone());
                    }
                    url.join(suffix)
                        .ok()
                        .filter(|joined| joined.as_str().starts_with(url.as_str()))
                })
                .ok_or_else(|| format!("the import map blocks '{name}'")),
        )
    })
}

/// Resolve an absolute or relative URL. A bare specifier has no URL of its own.
fn url_like(base: Option<&url::Url>, name: &str) -> Option<Result<url::Url, String>> {
    if let Ok(url) = url::Url::parse(name) {
        return Some(Ok(url));
    }
    if !(name.starts_with('/') || name.starts_with("./") || name.starts_with("../")) {
        return None;
    }
    Some(
        base.ok_or_else(|| "no base url".to_owned())
            .and_then(|from| {
                from.join(name)
                    .map_err(|e| format!("cannot resolve '{name}': {e}"))
            }),
    )
}

/// Whether `url` is the synthetic name an inline module goes by: the page's URL with a fragment that
/// tells the page's inline modules apart.
fn is_inline_name(url: &url::Url) -> bool {
    url.fragment().is_some_and(|fragment| {
        fragment.starts_with("inline-module-") || fragment.starts_with("added-module-")
    })
}

/// Declare the module `name` with its `import.meta.url`, the address a bundle builds its chunks' URLs
/// from (A module knows its own address): its name, or the page's URL for an inline module.
pub(crate) fn declare<'js>(
    ctx: &Ctx<'js>,
    name: &str,
    source: &str,
) -> rquickjs::Result<Module<'js, Declared>> {
    let module = Module::declare(ctx.clone(), name, source)?;
    let inline = url::Url::parse(name).ok().filter(is_inline_name);
    let address = inline.map(|mut url| {
        url.set_fragment(None);
        url.to_string()
    });
    module
        .meta()?
        .set("url", address.as_deref().unwrap_or(name))?;
    Ok(module)
}

fn resolve(
    map: &ImportMap,
    page: Option<&url::Url>,
    base: &str,
    name: &str,
) -> Result<url::Url, String> {
    let from = url::Url::parse(base).ok();
    let from = from.as_ref().or(page);
    let direct = url_like(from, name);
    let normalized = direct.as_ref().and_then(|url| url.as_ref().ok());
    // QuickJS gives inline modules synthetic names for identity, but their scope is the page's.
    let referrer = from.filter(|url| !is_inline_name(url)).or(page);
    map.resolve(referrer, normalized.map_or(name, url::Url::as_str))
        .or(direct)
        .unwrap_or_else(|| {
            Err(format!(
                "the bare specifier '{name}' needs an import map, which this build does not read"
            ))
        })
}

/// Whether the page may load a module from `url`: its own origin, its own files for a `file:` page, a
/// `data:` URL, or another http(s) origin, whose answer decides at the fetch.
pub(crate) fn allowed(page: Option<&url::Url>, url: &url::Url) -> bool {
    refusal(page, url).is_none()
}

/// Why the page may not load a module from `url`, or `None` when it may: [`allowed`] with the words
/// the import's error carries. A module on another http(s) origin is fetched by [`fetch_cors_bytes`],
/// and that answer, not this check, is what lets it run.
pub(crate) fn refusal(page: Option<&url::Url>, url: &url::Url) -> Option<String> {
    // A `data:` module is the page's own bytes, carried in the import: there is no origin to fetch
    // from and nothing else to reach. Its type, the page's policy and the module caps judge it.
    if url.scheme() == "data" {
        return None;
    }
    match page {
        Some(page) if page.scheme() == "file" && url.scheme() == "file" => {
            if in_folder(page, url) {
                return None;
            }
            // The reason first: QuickJS cuts a resolve error at 256 bytes, after the specifier and the page.
            Some(format!("outside the page's folder: {url}"))
        }
        Some(page) if super::same_origin(page, url) || cross_origin(page, url) => None,
        _ => Some(format!(
            "{url} is another origin, and this page may not load a module from it"
        )),
    }
}

/// Whether `url` is another http(s) origin than the http(s) page at `page`: its fetch is a CORS
/// request, and only that answer decides whether the module runs.
pub(crate) fn cross_origin(page: &url::Url, url: &url::Url) -> bool {
    let http = |u: &url::Url| matches!(u.scheme(), "http" | "https");
    http(page) && http(url) && !super::same_origin(page, url)
}

/// A module's bytes from another origin: a CORS request that names the page's `Origin`, carries no
/// cookies on any hop, and answers only when the other origin allows this page
/// (`Access-Control-Allow-Origin` `*` or the page's origin). An answer without it is a refusal, with
/// the origin named in the error, and is not tried again.
pub(crate) fn fetch_cors_bytes(
    page: &url::Url,
    url: &url::Url,
    cap: usize,
    referrer_policy: meow_net::ReferrerPolicy,
) -> Result<Vec<u8>, String> {
    let request = meow_net::PageRequest {
        url: url.as_str(),
        method: "GET",
        headers: &[],
        body: None,
        referrer_policy,
    };
    let response = meow_net::fetch_cors(page.as_str(), request).map_err(|e| e.to_string())?;
    if !(200..300).contains(&response.status) {
        return Err(format!("HTTP status {} for {url}", response.status));
    }
    if response.body.len() > cap {
        return Err(format!("over {cap} bytes: {url}"));
    }
    Ok(response.body)
}

/// Whether the file at `url` lies in the folder of the `file:` page at `page`, or below it. Both are
/// judged where they really are, so a symlink in the folder that points out of it is outside. A page
/// at the disk's root has the whole disk under its folder, so there only the root's own files count.
/// A path that cannot be resolved (a file that is not there) is judged as written; its load then
/// fails on its own.
fn in_folder(page: &url::Url, url: &url::Url) -> bool {
    folder_path(page, url).is_some()
}

/// [`in_folder`]'s judgement, with the path it judged: the file's real path when it lies in the page's
/// folder. The loader opens this path, never the URL's, so a symlink swapped in after the check cannot
/// carry the read out of the folder.
fn folder_path(page: &url::Url, url: &url::Url) -> Option<std::path::PathBuf> {
    if url.host() != page.host() {
        return None;
    }
    let (Ok(page_path), Ok(path)) = (page.to_file_path(), url.to_file_path()) else {
        return None;
    };
    let folder = page_path.parent()?;
    let real = |p: &std::path::Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let folder = real(folder);
    let path = real(&path);
    let inside = if folder.parent().is_none() {
        path.parent() == Some(folder.as_path())
    } else {
        path.starts_with(&folder)
    };
    inside.then_some(path)
}

/// A `data:` module: its source and the size of its body, or why it is not one. Only a JavaScript
/// media type runs — `text/javascript`, `application/javascript`, or the URL naming no type at all,
/// which is how a page writes out a body it already has; every other type is refused before the body
/// is decoded, so a type this build will not run costs it nothing. The body is read through the
/// shared decoder under the cap a fetched module's response is read under, so a `data:` module cannot
/// carry more than one.
fn data_module(url: &str, body_cap: usize) -> Result<(String, usize), String> {
    let (meta, _) = url
        .split_once(',')
        .ok_or_else(|| "bad data: URL: no comma".to_owned())?;
    let kind = meta
        .strip_prefix("data:")
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if !matches!(
        kind.as_str(),
        "" | "text/javascript" | "application/javascript"
    ) {
        return Err(format!("a data: module is not JavaScript: {kind}"));
    }
    let bytes = meow_net::decode_data_url(url, body_cap).map_err(|e| e.to_string())?;
    Ok((meow_net::decode(&bytes, None).0, bytes.len()))
}

/// A module `<script>` whose `src` is a `data:` URL: its source and body size, decoded exactly as the
/// same URL is as an import, under the same cap and the same media-type rule.
pub(crate) fn data_script(url: &str) -> Result<(String, usize), String> {
    data_module(url, body_cap())
}

/// A module's source for the page at `page`: a `data:` module from its own URL, a `file:` module from
/// a `file:` page judged again here and read from the real path the check judged, a module on another
/// origin through a CORS request whose answer decides it; anything else is the shared script fetch.
fn fetch_module(
    page: Option<&url::Url>,
    url: &str,
    body_cap: usize,
    referrer: meow_net::ReferrerPolicy,
) -> Result<(String, usize), String> {
    if url.starts_with("data:")
        && let Ok(target) = url::Url::parse(url)
    {
        return data_module(target.as_str(), body_cap);
    }
    if let Some(page) = page
        && page.scheme() == "file"
        && let Ok(target) = url::Url::parse(url)
        && target.scheme() == "file"
    {
        // The reason first: QuickJS cuts a loading error at 256 bytes.
        let path = folder_path(page, &target)
            .ok_or_else(|| format!("outside the page's folder: {target}"))?;
        let bytes = read_module_file(&path)?;
        return Ok((meow_net::decode(&bytes, None).0, bytes.len()));
    }
    if let Some(page) = page
        && let Ok(target) = url::Url::parse(url)
        && cross_origin(page, &target)
    {
        let bytes = fetch_cors_bytes(page, &target, body_cap, referrer)?;
        return Ok((meow_net::decode(&bytes, None).0, bytes.len()));
    }
    super::fetch(page, url, None, false, referrer)
}

/// Read a module's file at `path`: the real path [`folder_path`] judged, which is what the loader
/// opens rather than the URL's. A symlink or FIFO swapped in at the final component after that
/// judgement is refused, not followed or waited on: the open is made without following a link and
/// without blocking ([`open_no_follow`]), and the opened file's own metadata (a regular file, the
/// same device and inode) is checked before anything is read ([`opened_regular`]). Anything but a
/// regular file is refused, and the read is capped as every file read is.
fn read_module_file(path: &std::path::Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let io = |e: std::io::Error| format!("{}: {e}", path.display());
    let before = std::fs::symlink_metadata(path).map_err(io)?;
    if before.file_type().is_symlink() {
        return Err(format!(
            "a symlink at the final path component: {}",
            path.display()
        ));
    }
    if !before.is_file() {
        return Err(format!("not a regular file: {}", path.display()));
    }
    let file = opened_regular(path, &before)?;
    let mut bytes = Vec::new();
    file.take(meow_net::MAX_BODY_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() > meow_net::MAX_BODY_BYTES {
        return Err(format!(
            "over {} bytes: {}",
            meow_net::MAX_BODY_BYTES,
            path.display()
        ));
    }
    Ok(bytes)
}

/// [`read_module_file`]'s open and check: the opened file must be the regular file `before`
/// described — same device and inode — so a swap between the path's stat and this open is refused.
/// The open itself ([`meow_net::open_no_follow`]) does not follow a symlink at the final component and
/// does not block on a FIFO; it covers the last component only, and the folder check's canonicalize
/// is the guard for a directory swapped in the middle of the path.
fn opened_regular(
    path: &std::path::Path,
    before: &std::fs::Metadata,
) -> Result<std::fs::File, String> {
    let io = |e: std::io::Error| format!("{}: {e}", path.display());
    let opened = meow_net::open_no_follow(path).map_err(io)?;
    let after = opened.metadata().map_err(io)?;
    if !after.is_file() {
        return Err(format!("not a regular file: {}", path.display()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (before.dev(), before.ino()) != (after.dev(), after.ino()) {
            return Err(format!(
                "the file changed while it was opened: {}",
                path.display()
            ));
        }
    }
    #[cfg(not(unix))]
    let _ = before;
    Ok(opened)
}

/// The specifiers of a module's static `import`/`export … from` statements, found by a scan that
/// does not parse: a string in a comment or a template may be listed too (it is only fetched ahead),
/// and one the scan misses is fetched when QuickJS asks for it.
pub(crate) fn static_imports(src: &str) -> Vec<String> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    // The next `;` and the next `from`, each looked for again only once passed, and the last `from`
    // read: a module that repeats `import` and never ends the statement is still read once.
    let (mut semi, mut from, mut read) = (0, 0, 0);
    let next = |word: &str, known: &mut usize, at: usize| {
        if *known < at {
            *known = src[at..].find(word).map_or(src.len(), |e| at + e);
        }
        *known
    };
    let mut i = 0;
    while i < bytes.len() && out.len() < MAX_MODULES {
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
        let after = i + keyword;
        let stop = next(";", &mut semi, after);
        let mut end = stop.min(i + 4096);
        while !src.is_char_boundary(end) {
            end -= 1;
        }
        let trimmed = src[after..end].trim_start();
        if rest.starts_with("import") && trimmed.starts_with('(') {
            i += keyword;
            continue;
        }
        let quoted = if trimmed.starts_with(['"', '\'']) {
            Some(trimmed)
        } else {
            let f = next("from", &mut from, after);
            (f + 4 <= end && f != read).then(|| {
                read = f;
                src[f + 4..stop].trim_start()
            })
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
    let policy = state.borrow().policy.clone();
    let policy = &*policy.borrow();
    let referrer = policy.referrer();
    let mut seen: HashSet<String> = roots.iter().map(|(name, _)| name.clone()).collect();
    let mut level: Vec<String> = Vec::new();
    for (name, src) in roots {
        queue_imports(&state.borrow(), policy, name, src, &mut seen, &mut level);
    }
    while !level.is_empty() && Instant::now() < deadline {
        let room = MAX_MODULES.saturating_sub(state.borrow().fetched.len());
        level.truncate(room);
        if level.is_empty() {
            break;
        }
        // Detached threads, not scoped ones: the page's thread stops waiting at the deadline, and a
        // fetch still out then ends on its own thread within the network timeout.
        let urls = Arc::new(std::mem::take(&mut level));
        let cursor = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = channel::<(String, Fetched)>();
        // Read here, on the page's thread: a test's cap is a thread-local, and the workers below
        // start with the value the page had.
        let body_cap = body_cap();
        for _ in 0..PREFETCH_THREADS.min(urls.len()) {
            // No slot, no thread: what the prefetch does not bring falls to the loader.
            let Some(site_slot) = SiteSlot::take(&state.borrow().live) else {
                break;
            };
            let Some(slot) = crate::LiveSlot::take(&LIVE_MODULE_FETCHES, MAX_LIVE_MODULE_FETCHES)
            else {
                break;
            };
            let (urls, cursor, tx, page) = (urls.clone(), cursor.clone(), tx.clone(), page.clone());
            let worker = move || {
                let _live = slot;
                let _site = site_slot;
                loop {
                    let at = cursor.fetch_add(1, Ordering::Relaxed);
                    let Some(url) = urls.get(at) else { break };
                    if Instant::now() >= deadline {
                        break;
                    }
                    let got = fetch_module(page.as_ref(), url, body_cap, referrer);
                    if tx.send((url.clone(), got)).is_err() {
                        break;
                    }
                }
            };
            if std::thread::Builder::new()
                .name("meow-module".into())
                .spawn(worker)
                .is_err()
            {
                break;
            }
        }
        drop(tx);
        let mut results = Vec::new();
        while results.len() < urls.len() {
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(got) => results.push(got),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
            }
        }
        let mut next = Vec::new();
        let mut st = state.borrow_mut();
        for (url, got) in results {
            let got = got.map(|(text, size)| {
                st.bytes += size;
                text
            });
            if let Ok(src) = &got {
                queue_imports(&st, policy, &url, src, &mut seen, &mut next);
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

/// Whether the page's policy admits a module at `url`: a `data:` URL is judged as the classic script
/// it is — `script-src` has to name it, and the importing module's nonce does not carry to it — while
/// every other URL is a module import, which inherits its root's nonce (CSP3).
fn admits(policy: &meow_net::ScriptPolicy, document: &str, url: &url::Url) -> bool {
    if url.scheme() == "data" {
        return policy.allows_external(document, url.as_str(), None);
    }
    policy.allows_module_import(document, url.as_str())
}

/// Add the allowed imports of the module `name` that have not been seen to `out`.
fn queue_imports(
    state: &ModuleState,
    policy: &meow_net::ScriptPolicy,
    name: &str,
    src: &str,
    seen: &mut HashSet<String>,
    out: &mut Vec<String>,
) {
    let page = state.page.as_ref();
    let document = page.map_or("", url::Url::as_str);
    for spec in static_imports(src) {
        if let Ok(url) = resolve(&state.import_map, page, name, &spec)
            && allowed(page, &url)
            && admits(policy, document, &url)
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
        let mut state = self.state.borrow_mut();
        state.started = true;
        let page = state.page.as_ref();
        let url = resolve(&state.import_map, page, base, name).map_err(|why| {
            Error::new_resolving_message(message_name(base), message_name(name), why)
        })?;
        if let Some(why) = refusal(page, &url) {
            return Err(Error::new_resolving_message(
                message_name(base),
                message_name(name),
                why,
            ));
        }
        let document = page.map_or("", url::Url::as_str);
        if !admits(&state.policy.borrow(), document, &url) {
            return Err(Error::new_resolving_message(
                message_name(base),
                message_name(name),
                "refused by the page's Content-Security-Policy",
            ));
        }
        Ok(url.to_string())
    }
}

/// QuickJS's loader for this page: a source fetched ahead, else one fetched now, on a thread of its
/// own while the page's thread waits for it no later than the running script's `deadline`. The wait
/// is the script's time, charged like the rest of it; a fetch still out at the deadline fails the
/// import and ends on its own thread within the network timeout.
pub(crate) struct PageLoader {
    pub(crate) state: Modules,
    pub(crate) deadline: Rc<Cell<Instant>>,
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
                            message_name(name),
                            format!("over {MAX_MODULES} modules"),
                        ));
                    }
                    if st.bytes >= MAX_MODULE_BYTES {
                        return Err(Error::new_loading_message(
                            message_name(name),
                            format!("module sources over {} MiB", MAX_MODULE_BYTES >> 20),
                        ));
                    }
                }
                let wait = self
                    .deadline
                    .get()
                    .saturating_duration_since(Instant::now());
                // A spent budget, or the site's share (or the browser's threads) all busy, starts
                // no thread.
                if wait.is_zero() {
                    return Err(Error::new_loading_message(
                        message_name(name),
                        "the script budget is spent",
                    ));
                }
                let Some(site_slot) = SiteSlot::take(&self.state.borrow().live) else {
                    return Err(Error::new_loading_message(
                        message_name(name),
                        "too many module fetches in flight for this site",
                    ));
                };
                let Some(slot) =
                    crate::LiveSlot::take(&LIVE_MODULE_FETCHES, MAX_LIVE_MODULE_FETCHES)
                else {
                    return Err(Error::new_loading_message(
                        message_name(name),
                        "too many module fetches in flight in this browser",
                    ));
                };
                let (tx, rx) = sync_channel(1);
                let url = name.to_owned();
                // Read here, on the page's thread, before the fetch's own thread starts.
                let body_cap = body_cap();
                let referrer = self.state.borrow().policy.borrow().referrer();
                let started = std::thread::Builder::new()
                    .name("meow-module".into())
                    .spawn(move || {
                        let _live = slot;
                        let _site = site_slot;
                        tx.send(fetch_module(page.as_ref(), &url, body_cap, referrer))
                            .ok();
                    });
                let got = match started {
                    Err(_) => Err("could not start the module's fetch".to_owned()),
                    Ok(_) => rx.recv_timeout(wait).unwrap_or_else(|_| {
                        Err("the module did not arrive within the script's budget".to_owned())
                    }),
                };
                got.map(|(text, size)| {
                    self.state.borrow_mut().bytes += size;
                    text
                })
            }
        };
        self.state.borrow_mut().loaded += 1;
        let source = source.map_err(|why| Error::new_loading_message(message_name(name), why))?;
        declare(ctx, name, &source)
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
    fn the_scan_reads_a_module_without_semicolons() {
        let far = "x ".repeat(2040);
        let src = format!(
            "export function f() {{ {far} }}\nimport a from './a.js'\nimport './b.js'\nexport * from './c.js'"
        );
        assert_eq!(static_imports(&src), ["./a.js", "./b.js", "./c.js"]);
    }

    #[test]
    fn the_scan_stays_linear_on_a_module_that_never_ends_a_statement() {
        for word in [
            "import ",
            "import from ",
            "import from \"",
            "import x from 'y' ",
        ] {
            let src = word.repeat((2 << 20) / word.len());
            let started = Instant::now();
            let found = static_imports(&src).len();
            let took = started.elapsed();
            assert!(found <= MAX_MODULES, "{word:?}: {found} names");
            assert!(took.as_secs() < 3, "{word:?}: 2 MiB took {took:?}");
        }
    }

    #[test]
    fn specifiers_resolve_against_the_importer_and_bare_ones_are_refused() {
        let page = url::Url::parse("http://a.test/app/page.html").unwrap();
        let r = |base: &str, name: &str| {
            resolve(&ImportMap::default(), Some(&page), base, name).map(|u| u.to_string())
        };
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
        // Another http(s) origin is fetched, and its answer decides: a `file:` page still reads only
        // its own files.
        let other = url::Url::parse("http://b.test/m.js").unwrap();
        assert!(allowed(Some(&page), &other));
        assert!(cross_origin(&page, &other));
        let local = url::Url::parse("file:///m.js").unwrap();
        assert!(!allowed(Some(&page), &local));
        let on_disk = url::Url::parse("file:///home/page.html").unwrap();
        assert!(!allowed(Some(&on_disk), &other));
    }

    /// The loader opens the path the folder check judged, not the URL's path: a module that is a
    /// symlink out of the page's folder is refused by the load itself, so a link swapped in after
    /// the import was resolved reaches nothing.
    #[cfg(unix)]
    #[test]
    fn the_loader_refuses_a_file_module_that_leads_out_of_the_folder() {
        // Under the workspace's target/tmp, as the tests' own scratch dirs are, never /tmp.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("meow-module-load-{}", std::process::id()));
        let inner = dir.join("site");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(dir.join("secret.js"), "export const s = 'secret';").unwrap();
        std::fs::write(inner.join("ok.js"), "export const o = 'ok';").unwrap();
        let _ = std::fs::remove_file(inner.join("link.js"));
        std::os::unix::fs::symlink(dir.join("secret.js"), inner.join("link.js")).unwrap();
        let page = url::Url::from_file_path(inner.join("page.html")).unwrap();
        let link = url::Url::from_file_path(inner.join("link.js")).unwrap();
        let ok = url::Url::from_file_path(inner.join("ok.js")).unwrap();
        let got = fetch_module(
            Some(&page),
            link.as_str(),
            meow_net::MAX_BODY_BYTES,
            Default::default(),
        );
        let fine = fetch_module(
            Some(&page),
            ok.as_str(),
            meow_net::MAX_BODY_BYTES,
            Default::default(),
        );
        let _ = std::fs::remove_dir_all(&dir);
        let why = got.expect_err("the loader read a file outside the page's folder");
        assert!(why.starts_with("outside the page's folder"), "{why}");
        assert!(fine.is_ok_and(|(text, _)| text.contains("'ok'")));
    }

    /// A `data:` module is judged by its own type and body: the JavaScript types and a URL naming
    /// none are its source, anything else is refused before the body is decoded.
    #[test]
    fn a_data_module_is_judged_by_its_type_and_its_body() {
        let body = |url: &str| data_module(url, meow_net::MAX_BODY_BYTES);
        assert_eq!(
            body("data:text/javascript,export const v = 1").unwrap().0,
            "export const v = 1"
        );
        assert_eq!(
            body("data:application/javascript;charset=utf-8,%65xport const v = 1")
                .unwrap()
                .0,
            "export const v = 1"
        );
        assert_eq!(
            body("data:,export const v = 1").unwrap().0,
            "export const v = 1"
        );
        assert_eq!(
            body("data:text/javascript;base64,ZXhwb3J0IGNvbnN0IHYgPSAx")
                .unwrap()
                .0,
            "export const v = 1"
        );
        assert!(body("data:text/plain,export const v = 1").is_err());
        assert!(body("data:application/x-javascript,export const v = 1").is_err());
        assert!(body("data:nocomma").is_err());
    }

    /// A `data:` module has no base of its own: a relative import inside it names nothing, and is
    /// never resolved against the page.
    #[test]
    fn a_relative_import_inside_a_data_module_has_no_base() {
        let page = url::Url::parse("http://a.test/app/page.html").unwrap();
        assert!(
            resolve(
                &ImportMap::default(),
                Some(&page),
                "data:text/javascript,import './x.js'",
                "./x.js"
            )
            .is_err()
        );
    }

    /// A page at the disk's root may import the root's own files, and nothing in a folder under it.
    #[test]
    fn a_root_page_imports_only_the_roots_own_files() {
        let page = url::Url::parse("file:///page.html").unwrap();
        let at = |u: &str| allowed(Some(&page), &url::Url::parse(u).unwrap());
        assert!(at("file:///m.js"));
        assert!(!at("file:///etc/m.js"));
        assert!(!at("file:///home/someone/m.js"));
    }

    /// A symlink swapped in at the final path component after the folder check judged the path is
    /// refused, not followed: the read stays on the file the check saw. The link points inside the
    /// folder, so only the open-time guard can refuse it.
    #[cfg(unix)]
    #[test]
    fn a_symlink_at_the_final_component_is_refused() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("meow-module-symlink-{}", std::process::id()));
        let inner = dir.join("site");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(inner.join("ok.js"), "export const o = 'ok';").unwrap();
        let link = inner.join("link.js");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(inner.join("ok.js"), &link).unwrap();
        let got = read_module_file(&link);
        let _ = std::fs::remove_dir_all(&dir);
        let why = got.expect_err("the loader followed a symlink at the final component");
        assert!(why.contains("symlink"), "{why}");
    }

    /// The open refuses a swap the stat could not: `before` describes a regular file, the path is a
    /// symlink to the same inode by the time the open runs, so the device and inode comparison cannot
    /// tell the two apart — only `O_NOFOLLOW` refuses the link itself.
    #[cfg(unix)]
    #[test]
    fn a_symlink_swapped_in_after_the_stat_is_refused_by_the_open() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("meow-module-swap-link-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let real = dir.join("real.js");
        let path = dir.join("m.js");
        std::fs::write(&real, "export const o = 'ok';").unwrap();
        std::fs::hard_link(&real, &path).unwrap();
        let before = std::fs::symlink_metadata(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        let got = opened_regular(&path, &before);
        let _ = std::fs::remove_dir_all(&dir);
        got.expect_err("the open followed the symlink swapped in after the stat");
    }

    /// A FIFO swapped in where the stat saw a regular file must not stall the open: a blocking open
    /// of a pipe waits for a writer that no page can supply, which would hang the loader for ever.
    #[cfg(unix)]
    #[test]
    fn a_fifo_swapped_in_after_the_stat_does_not_block_the_open() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp")
            .join(format!("meow-module-swap-fifo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.js");
        std::fs::write(&path, "export const o = 'ok';").unwrap();
        let before = std::fs::symlink_metadata(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        let made = std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .expect("mkfifo");
        assert!(made.success(), "mkfifo failed: {made}");
        let (tx, rx) = std::sync::mpsc::channel();
        let open_at = path.clone();
        std::thread::spawn(move || {
            let _ = tx.send(opened_regular(&open_at, &before));
        });
        let got = rx.recv_timeout(std::time::Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&dir);
        let why = match got {
            Err(_) => panic!("the open blocked on a FIFO"),
            Ok(Ok(_)) => panic!("a FIFO was opened as a module file"),
            Ok(Err(why)) => why,
        };
        assert!(why.contains("not a regular file"), "{why}");
    }
}
