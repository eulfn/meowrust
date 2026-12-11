// The DOM surface over the native `n` functions (node ids in, node ids out). Wrappers are cached per id so
// `getElementById("a") === getElementById("a")`. A native call on a dead id throws, which is the stale handle.
// Events, timers and `__meow` (the host object the Rust side calls) live here too (D27).
(function (n, g) {
  const cache = new Map();
  // D100: `customElements`' registry, name -> the page's class, and the `whenDefined` promises still waiting.
  const ce = new Map();
  const ceWaiting = new Map();
  const kebab = (s) => s.replace(/[A-Z]/g, (m) => "-" + m.toLowerCase());
  // `el.dataset` is a view of the `data-*` attributes; property reads and writes go to the element
  // (F011 failure 5). It has no ownKeys, so a spread or `Object.keys` sees nothing — pages read named members.
  const datasetOf = (el) =>
    new Proxy({}, {
      get(_, p) {
        if (typeof p === "symbol") return undefined;
        const v = el.getAttribute("data-" + kebab(String(p)));
        return v == null ? undefined : v;
      },
      set(_, p, v) { el.setAttribute("data-" + kebab(String(p)), String(v)); return true; },
      has(_, p) { return el.getAttribute("data-" + kebab(String(p))) != null; },
    });

  // F011 failure 5 (D80): a debug build run with `MEOW_JS_TRACE_MISSING=1` records every read of a
  // member the bindings do not know as `meow-js: missing <interface>.<member>`, so the compat survey
  // names what a page wanted. Otherwise nothing is wrapped. Symbols and the engine's own probes
  // (`then`, `toJSON`, `$$typeof`, …) are not page reads and are passed through.
  const DEBUG = n.debug();
  const PROBES = new Set(["then", "toJSON", "inspect", "$$typeof", "__esModule"]);
  const watch = (target, name) =>
    DEBUG
      ? new Proxy(target, {
          get(t, prop, recv) {
            if (typeof prop === "symbol" || PROBES.has(prop) || prop in t) {
              return Reflect.get(t, prop, recv);
            }
            n.missing(name + "." + String(prop));
            return undefined;
          },
        })
      : target;

  const wrap = (id) => {
    if (id == null) return null;
    let e = cache.get(id);
    if (!e) {
      if (n.kind(id) === 3) e = new Text(id);
      else {
        const tag = n.tag(id);
        e = tag === "link" ? new HTMLLinkElement(id)
          : tag === "script" ? new HTMLScriptElement(id)
          : new HTMLElement(id);
        const def = ce.get(tag);
        if (def) Object.setPrototypeOf(e, def.prototype);
      }
      e = watch(e, e.constructor.name);
      cache.set(id, e);
    }
    return e;
  };
  const idOf = (e) => {
    if (!(e instanceof Node)) throw new TypeError("argument is not a Node");
    return e._id;
  };
  const errText = (e) => { try { return String(e); } catch (_) { return "unprintable exception"; } };

  // --- listeners (shared by elements, document, window) ---
  const ET = {
    addEventListener(t, f, o) {
      if (typeof f !== "function" && !(f && typeof f.handleEvent === "function")) return;
      t = String(t);
      const a = ((this._l ??= {})[t] ??= []);
      if (a.some((x) => x.f === f)) return;
      a.push({ f, once: !!(o && typeof o === "object" && o.once) });
    },
    removeEventListener(t, f) {
      const a = this._l && this._l[String(t)];
      const i = a ? a.findIndex((x) => x.f === f) : -1;
      if (i >= 0) a.splice(i, 1);
    },
    dispatchEvent(ev) {
      ev.target = ev.target || this;
      walk(ev, ev.bubbles ? pathOf(this) : [this]);
      return !ev.defaultPrevented;
    },
  };
  class Ev {
    constructor(type, init) {
      this.type = type;
      this.bubbles = false;
      this.cancelable = true;
      this.defaultPrevented = false;
      this.timeStamp = n.now();
      Object.assign(this, init);
      this._stop = this._imm = false;
    }
    preventDefault() { if (this.cancelable) this.defaultPrevented = true; }
    stopPropagation() { this._stop = true; }
    stopImmediatePropagation() { this._stop = this._imm = true; }
    // For `document.createEvent("Event")`; a browser's createEvent returns an uninitialized event.
    initEvent(type, bubbles, cancelable) {
      this.type = String(type);
      this.bubbles = !!bubbles;
      this.cancelable = cancelable === undefined ? false : !!cancelable;
    }
  }
  // An inline `onclick="..."` becomes a function once per (element, source).
  const attrHandler = (el, type) => {
    const src = n.getAttr(el._id, "on" + type);
    if (src == null) return null;
    const c = (el._ah ??= {})[type];
    if (c && c.src === src) return c.fn;
    let fn = null;
    try { fn = new Function("event", src); } catch (e) { n.err("on" + type + " attribute", errText(e)); }
    el._ah[type] = { src, fn };
    return fn;
  };
  const invoke = (t, ev) => {
    ev.currentTarget = t;
    const calls = [];
    // `hasOwnProperty` so the read-watch proxy does not report a missing `onX` handler (D78).
    let h = Object.prototype.hasOwnProperty.call(t, "on" + ev.type) ? t["on" + ev.type] : undefined;
    if (typeof h !== "function" && t instanceof Element) h = attrHandler(t, ev.type);
    if (typeof h === "function") calls.push({ f: h, prop: true });
    const a = t._l && t._l[ev.type];
    if (a) calls.push(...a);
    for (const c of calls) {
      if (ev._imm) break;
      n.budget();
      try {
        if (c.once) ET.removeEventListener.call(t, ev.type, c.f);
        const r = typeof c.f === "function" ? c.f.call(t, ev) : c.f.handleEvent(ev);
        if (c.prop && r === false) ev.preventDefault();
      } catch (e) {
        n.err(ev.type + " handler", errText(e));
      }
    }
  };
  const walk = (ev, path) => {
    for (const t of path) {
      if (ev._stop) break;
      invoke(t, ev);
    }
    ev.currentTarget = null;
  };
  const pathOf = (t) => {
    const p = [];
    for (let e = t; e; e = e.parentNode) p.push(e);
    return p;
  };

  class Node {
    constructor(id) { this._id = id; this._l = {}; }
    get parentNode() {
      const p = n.parent(this._id);
      if (p != null) return wrap(p);
      return this === document.documentElement ? document : null;
    }
    // The root element's parent is the document, which is not an element (`closest` and `remove` walk up to it).
    get parentElement() {
      if (this === document.documentElement) return null;
      const p = n.parent(this._id);
      return p == null ? null : wrap(p);
    }
    get childNodes() { return this._kids(); }
    get firstChild() { return this._kids()[0] ?? null; }
    get lastChild() { const k = this._kids(); return k[k.length - 1] ?? null; }
    get nextSibling() { return this._sib(1); }
    get previousSibling() { return this._sib(-1); }
    get textContent() { return n.getText(this._id); }
    set textContent(v) { n.setText(this._id, String(v)); }
    _kids() { return this.nodeType === 1 ? n.kids(this._id).map(wrap) : []; }
    _sib(d) {
      const p = this.parentElement;
      if (!p) return null;
      const k = p.childNodes;
      return k[k.indexOf(this) + d] ?? null;
    }
    // ChildNode (D101): strings become text nodes, as in a browser.
    _nodes(items) { return items.map((x) => (x instanceof Node ? x : document.createTextNode(String(x)))); }
    before(...items) {
      const p = this.parentElement;
      if (p) for (const k of this._nodes(items)) p.insertBefore(k, this);
    }
    after(...items) {
      const p = this.parentElement;
      if (!p) return;
      const ref = this.nextSibling;
      for (const k of this._nodes(items)) p.insertBefore(k, ref);
    }
    replaceWith(...items) {
      const p = this.parentElement;
      if (!p) return;
      const ref = this.nextSibling;
      p.removeChild(this);
      for (const k of this._nodes(items)) p.insertBefore(k, ref);
    }
    remove() {
      const p = this.parentElement;
      if (p) p.removeChild(this);
    }
  }
  Object.assign(Node.prototype, ET);
  class Text extends Node {
    get nodeType() { return 3; }
    get nodeName() { return "#text"; }
    get data() { return this.textContent; }
    set data(v) { this.textContent = v; }
    get nodeValue() { return this.textContent; }
    set nodeValue(v) { this.textContent = v; }
  }
  class Element extends Node {
    constructor(id) {
      super(id);
      this.style = new Proxy({}, {
        set(_, p, v) { n.setStyle(id, kebab(String(p)), String(v)); return true; },
      });
      this.classList = {
        _l() { return (n.getAttr(id, "class") || "").split(/\s+/).filter(Boolean); },
        _s(a) { n.setAttr(id, "class", a.join(" ")); },
        contains(c) { return this._l().includes(String(c)); },
        add(...cs) { const a = this._l(); for (const c of cs) if (!a.includes(String(c))) a.push(String(c)); this._s(a); },
        remove(...cs) { this._s(this._l().filter((x) => !cs.map(String).includes(x))); },
        toggle(c, force) {
          c = String(c);
          const on = force === undefined ? !this.contains(c) : !!force;
          if (on) this.add(c); else this.remove(c);
          return on;
        },
        get length() { return this._l().length; },
        toString() { return n.getAttr(id, "class") || ""; },
      };
    }
    get nodeType() { return 1; }
    get nodeName() { return this.tagName; }
    get tagName() { return n.tag(this._id).toUpperCase(); }
    get id() { return n.getAttr(this._id, "id") ?? ""; }
    set id(v) { n.setAttr(this._id, "id", String(v)); }
    get className() { return n.getAttr(this._id, "class") ?? ""; }
    set className(v) { n.setAttr(this._id, "class", String(v)); }
    get value() { return n.getValue(this._id) ?? ""; }
    set value(v) { n.setValue(this._id, String(v)); }
    get innerHTML() { return n.getHtml(this._id); }
    set innerHTML(v) { n.setHtml(this._id, String(v)); }
    get children() { return this.childNodes.filter((k) => k.nodeType === 1); }
    getAttribute(name) { return n.getAttr(this._id, String(name)) ?? null; }
    setAttribute(name, v) { n.setAttr(this._id, String(name), String(v)); }
    appendChild(c) { n.append(this._id, idOf(c)); return c; }
    insertBefore(c, ref) {
      if (ref == null) { n.append(this._id, idOf(c)); return c; }
      n.insertBefore(this._id, idOf(c), idOf(ref));
      return c;
    }
    removeChild(c) { n.remove(this._id, idOf(c)); return c; }
    querySelector(s) { return wrap(n.queryIn(this._id, String(s))); }
    querySelectorAll(s) { return n.queryAllIn(this._id, String(s)).map(wrap); }
    // ParentNode (D101).
    prepend(...items) {
      const ref = this.firstChild;
      for (const k of this._nodes(items)) this.insertBefore(k, ref);
    }
    append(...items) { for (const k of this._nodes(items)) this.appendChild(k); }
    // shortcut: runs the document-wide query (so an ancestor in the selector is matched, which a query scoped
    // to the parent might not) and looks for this node: O(page) per call, and false for an element that is not
    // in the document. A native selector match would fix both.
    matches(s) { return document.querySelectorAll(s).includes(this); }
    closest(s) {
      for (let e = this; e && e.nodeType === 1; e = e.parentElement) if (e.matches(s)) return e;
      return null;
    }
    get innerText() { return this.textContent; }
    set innerText(v) { this.textContent = v; }
    // A page's script runs before the document has been laid out, so the box is zero here — a layout
    // query would read the same (F011 failure 5).
    get offsetWidth() { return 0; }
    get offsetHeight() { return 0; }
    canPlayType() { return ""; }
    get firstElementChild() { return this.children[0] ?? null; }
    get nextElementSibling() {
      for (let e = this.nextSibling; e; e = e.nextSibling) if (e.nodeType === 1) return e;
      return null;
    }
    get previousElementSibling() {
      for (let e = this.previousSibling; e; e = e.previousSibling) if (e.nodeType === 1) return e;
      return null;
    }
    getAttributeNames() { return n.attrNames(this._id); }
    get dataset() { return datasetOf(this); }
    // No canvas backend here; a browser without one answers null and the caller must cope.
    getContext() { return null; }
    // A template's real `.content` is a DocumentFragment; the element stands in, so the fragment's
    // child APIs (querySelector, appendChild) still work (F011 failure 5).
    get content() { return this; }
    insertAdjacentHTML(pos, html) {
      const t = document.createElement("div");
      t.innerHTML = String(html);
      const kids = t.childNodes.slice();
      const p = String(pos).toLowerCase();
      if (p === "beforeend") kids.forEach((k) => this.appendChild(k));
      else if (p === "afterbegin") { const ref = this.firstChild; kids.forEach((k) => this.insertBefore(k, ref)); }
      else if (p === "beforebegin" && this.parentNode) kids.forEach((k) => this.parentNode.insertBefore(k, this));
      else if (p === "afterend" && this.parentNode) { const ref = this.nextSibling; kids.forEach((k) => this.parentNode.insertBefore(k, ref)); }
      else throw new Error("insertAdjacentHTML: bad position " + pos);
    }
  }
  // F011 failure 5 (D80): the DOM interface objects a bundle feature-detects (`x instanceof
  // HTMLElement`), as subclasses of Element; `wrap` builds the one the tag names.
  // The URL-valued IDL attributes a loader reads back (`link.href.endsWith(...)`, `img.src`): the
  // attribute resolved against the document, "" when absent, and `undefined` on a tag that has no such
  // property, as in a browser. Script keeps its own `src` below.
  const urlAttr = (el, name, tags) => {
    if (!tags.includes(n.tag(el._id))) return undefined;
    const v = n.getAttr(el._id, name);
    return v == null || v === "" ? "" : n.resolve(v);
  };
  class HTMLElement extends Element {
    get href() { return urlAttr(this, "href", ["a", "area", "link", "base"]); }
    set href(v) { n.setAttr(this._id, "href", String(v)); }
    get src() { return urlAttr(this, "src", ["img", "iframe", "source", "audio", "video", "embed", "track", "input"]); }
    set src(v) { n.setAttr(this._id, "src", String(v)); }
  }
  class HTMLLinkElement extends HTMLElement {}
  class HTMLScriptElement extends HTMLElement {
    // `document.currentScript.src` is how a loader finds its own URL; an inline script reports the
    // document's URL (F011 failure 5).
    get src() {
      const s = n.getAttr(this._id, "src");
      return s == null || s === "" ? n.getHref() : n.resolve(s);
    }
    set src(v) { n.setAttr(this._id, "src", String(v)); }
  }
  g.HTMLElement = HTMLElement;
  g.HTMLLinkElement = HTMLLinkElement;
  g.HTMLScriptElement = HTMLScriptElement;
  const document = watch({
    nodeType: 9,
    _l: {},
    getElementById: (id) => wrap(n.byId(String(id))),
    querySelector: (s) => wrap(n.query(String(s))),
    querySelectorAll: (s) => n.queryAll(String(s)).map(wrap),
    createElement: (t) => wrap(n.create(String(t))),
    createTextNode: (s) => wrap(n.createText(String(s))),
    get body() { return wrap(n.query("body")); },
    get head() { return wrap(n.query("head")); },
    get documentElement() { return wrap(n.query("html")); },
    get title() { return n.getTitle(); },
    set title(v) { n.setTitle(String(v)); },
    // F011 failure 5 (D80): what the survey's pages asked the document for.
    get scripts() { return document.querySelectorAll("script"); },
    get currentScript() { const id = n.currentScript(); return id == null ? null : wrap(id); },
    get readyState() { return "complete"; },
    get hidden() { return false; },
    get cookie() { return ""; },
    set cookie(_v) {},
    get all() { return undefined; },
    get fonts() { return { ready: Promise.resolve() }; },
    getElementsByTagName(t) { return document.querySelectorAll(String(t)); },
    getElementsByClassName(c) {
      const sel = String(c).trim().split(/\s+/).filter(Boolean).map((x) => "." + x).join("");
      return sel ? document.querySelectorAll(sel) : [];
    },
    // A single-window shell is the focused window; a headless run has nothing else to focus.
    hasFocus() { return true; },
    createEvent(_type) { return new Ev(""); },
    get location() { return g.location; },
    set location(v) { g.location = v; },
  }, "Document");
  Object.assign(document, ET);
  const fmt = (a) => a.map((x) => { try { return String(x); } catch (_) { return "?"; } }).join(" ");
  g.document = document;
  g.window = g;
  // F011 failure 4 (D77): a bundle feature-detects `self` on its first line; it is the global object.
  g.self = g;
  g.console = {
    log: (...a) => n.log("log", fmt(a)),
    info: (...a) => n.log("log", fmt(a)),
    warn: (...a) => n.log("warn", fmt(a)),
    error: (...a) => n.log("error", fmt(a)),
  };
  Object.defineProperty(g, "_l", { value: {}, writable: true });
  for (const k of Object.keys(ET)) g[k] = (...a) => ET[k].apply(g, a);

  // --- storage: window.localStorage lives in one JSON file per origin (the natives own the origin,
  // the file and the byte count); window.sessionStorage is this document's alone. Both keep
  // insertion order like the spec, hold strings only, and throw QuotaExceededError past QUOTA.
  const QUOTA = n.storageQuota;
  const makeStorage = (persistent) => {
    const data = new Map();
    let loaded = false;
    const load = () => {
      if (!persistent || loaded) return;
      loaded = true;
      const text = n.storeLoad();
      if (!text) return;
      try {
        const o = JSON.parse(text);
        for (const k of Object.keys(o)) data.set(k, String(o[k]));
      } catch (_) {
        // A file we cannot parse is treated as empty; the next write replaces it.
      }
    };
    // A write starts from the file, not from this document's copy: another tab of the origin may have
    // written since `load`, and saving our stale map would erase its keys (P2-3). Reads stay on the
    // loaded copy. shortcut: a read can be stale until this tab's next write, upgrade with a native
    // storeSet/storeRemove that owns the map.
    const refresh = () => {
      if (!persistent) return;
      data.clear();
      loaded = false;
      load();
    };
    const bytes = () => {
      let total = 0;
      for (const [k, v] of data) total += n.storeBytes(k) + n.storeBytes(v);
      return total;
    };
    const snapshot = () => {
      const o = {};
      for (const [k, v] of data) o[k] = v;
      return JSON.stringify(o);
    };
    const save = () => {
      if (persistent) n.storeSave(snapshot());
    };
    return {
      getItem: (k) => {
        load();
        k = String(k);
        return data.has(k) ? data.get(k) : null;
      },
      setItem: (k, v) => {
        refresh();
        k = String(k);
        v = String(v);
        const had = data.has(k);
        const old = data.get(k);
        data.set(k, v);
        const text = persistent ? snapshot() : "";
        const undo = () => { if (had) data.set(k, old); else data.delete(k); };
        // The per-origin quota is the map's own bytes; the total across every origin is the native's,
        // asked with the UTF-8 byte length the file takes (not JS UTF-16 length, which undercounts a
        // non-ASCII value and let the save refuse it after the pre-check passed — S13/R4). A refusal
        // is a QuotaExceededError like the per-origin one.
        if (bytes() > QUOTA || (persistent && !n.storeFits(n.storeBytes(text)))) {
          undo();
          const e = new Error("the storage quota has been exceeded");
          e.name = "QuotaExceededError";
          throw e;
        }
        if (persistent) {
          // A save that throws (an I/O error) must not leave the value in the map (S13/R4).
          try { n.storeSave(text); } catch (e) { undo(); throw e; }
        }
      },
      removeItem: (k) => {
        refresh();
        if (data.delete(String(k))) save();
      },
      clear: () => {
        load();
        data.clear();
        save();
      },
      key: (i) => {
        load();
        const ks = Array.from(data.keys());
        return i >= 0 && i < ks.length ? ks[i] : null;
      },
      get length() {
        load();
        return data.size;
      },
    };
  };
  g.localStorage = makeStorage(true);
  g.sessionStorage = makeStorage(false);
  // F013 (D90): the components a page reads off `location` — `location.search` is what a page feeds to
  // URLSearchParams. One parse per distinct href, like a browser's cached location object.
  let locHref = "";
  let locParts = null;
  const locationParts = () => {
    const href = n.getHref();
    if (locParts === null || locHref !== href) {
      locHref = href;
      locParts = n.urlParts(href, "");
    }
    return locParts;
  };
  const loc = {
    get href() { return n.getHref(); },
    set href(v) { n.navigate(String(v)); },
    assign(v) { n.navigate(String(v)); },
    // P2-5: `replace` and `reload` navigate too. shortcut: there is one history entry per navigation here, so
    // `replace` does not avoid adding one, and `reload` is a plain GET of the current address.
    replace(v) { n.navigate(String(v)); },
    reload() { n.navigate(n.getHref()); },
    get protocol() { return locationParts()[1]; },
    get hostname() { return locationParts()[2]; },
    get port() { return locationParts()[3]; },
    get host() { return locationParts()[4]; },
    get pathname() { return locationParts()[5]; },
    get search() { return locationParts()[6]; },
    get hash() { return locationParts()[7]; },
    get origin() { return locationParts()[8]; },
    toString() { return n.getHref(); },
  };
  // P2-5: `location = url` is the most common script redirect. A plain data property was replaced by the string
  // and navigated nowhere; an accessor on the global keeps the object and makes the assignment a navigation.
  Object.defineProperty(g, "location", {
    get: () => loc,
    set: (v) => { n.navigate(String(v)); },
    enumerable: true,
    configurable: true,
  });
  g.Event = Ev;
  g.performance = { now: () => n.now() };
  // F011 failure 4 (D77): a browser's `navigator`, so a bundle that feature-detects it (or reads
  // `userAgent`) runs. `userAgent` is exactly the string every request sends (D52), from one native.
  const userAgent = n.userAgent();
  g.navigator = {
    userAgent,
    appName: "Netscape",
    appVersion: userAgent.replace(/^Mozilla\//, ""),
    platform: "Linux x86_64",
    language: "en",
    languages: Object.freeze(["en"]),
    onLine: true,
    cookieEnabled: true,
    doNotTrack: null,
  };

  // F013 (D90): `URL` and `URLSearchParams`, which mozilla.org's bundles build and did not find. The
  // parsing is the loader's own (`n.urlParts`/`n.urlSet`, the `url` crate), so a page cannot see a URL
  // the shell would fetch differently; this file only decides what the class looks like.
  const formEnc = (s) =>
    encodeURIComponent(String(s))
      .replace(/%20/g, "+")
      .replace(/[!'()~]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase());
  const formDec = (s) => {
    try { return decodeURIComponent(s.replace(/\+/g, " ")); } catch (_) { return s; }
  };
  class URLSearchParams {
    /** `onChange` re-reads the query of a `URL` whose `searchParams` this is (the spec's live view). */
    constructor(init, onChange) {
      this._p = [];
      this._m = typeof onChange === "function" ? onChange : null;
      if (init == null) return;
      if (init instanceof URLSearchParams) {
        this._p = init._p.map(([k, v]) => [k, v]);
      } else if (typeof init === "object") {
        for (const k of Object.keys(init)) this._p.push([String(k), String(init[k])]);
      } else {
        for (const part of String(init).replace(/^\?/, "").split("&")) {
          if (!part) continue;
          const i = part.indexOf("=");
          this._p.push(i < 0 ? [formDec(part), ""] : [formDec(part.slice(0, i)), formDec(part.slice(i + 1))]);
        }
      }
    }
    _changed() { if (this._m) this._m(this.toString()); }
    get size() { return this._p.length; }
    append(k, v) { this._p.push([String(k), String(v)]); this._changed(); }
    delete(k) { const n = String(k); this._p = this._p.filter(([a]) => a !== n); this._changed(); }
    get(k) { const n = String(k); const e = this._p.find(([a]) => a === n); return e ? e[1] : null; }
    getAll(k) { const n = String(k); return this._p.filter(([a]) => a === n).map(([, v]) => v); }
    has(k) { const n = String(k); return this._p.some(([a]) => a === n); }
    set(k, v) {
      const n = String(k);
      const i = this._p.findIndex(([a]) => a === n);
      // The first occurrence takes the value in place; the rest go, as the spec says.
      if (i < 0) this._p.push([n, String(v)]);
      else this._p = this._p.filter((e, j) => j <= i || e[0] !== n).map((e, j) => (j === i ? [n, String(v)] : e));
      this._changed();
    }
    sort() { this._p.sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0)); this._changed(); }
    forEach(fn, self) { for (const [k, v] of this._p.slice()) fn.call(self, v, k, this); }
    keys() { return this._p.map(([k]) => k); }
    values() { return this._p.map(([, v]) => v); }
    entries() { return this._p.map(([k, v]) => [k, v]); }
    [Symbol.iterator]() { return this.entries()[Symbol.iterator](); }
    toString() { return this._p.map(([k, v]) => formEnc(k) + "=" + formEnc(v)).join("&"); }
  }
  // U8: with no base the input must itself be absolute, as in a browser; the native would resolve a relative
  // one against the document and call it a URL.
  const absoluteOrThrow = (input) => {
    if (!/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(String(input).trim())) throw new TypeError("Invalid URL: " + input);
  };
  class URL {
    constructor(input, base) {
      if (base == null) absoluteOrThrow(input);
      try {
        this._p = n.urlParts(String(input), base == null ? "" : String(base));
      } catch (_) {
        throw new TypeError("Invalid URL: " + input);
      }
      this._sp = null;
    }
    _set(field, v) { this._p = n.urlParts(n.urlSet(this._p[0], field, String(v)), ""); }
    get href() { return this._p[0]; }
    set href(v) {
      absoluteOrThrow(v);
      this._p = n.urlParts(String(v), "");
      this._sync();
    }
    // U8: a `searchParams` object a page already holds follows the URL's query when the URL is set directly.
    _sync() { if (this._sp) this._sp._p = new URLSearchParams(this._p[6])._p; }
    get protocol() { return this._p[1]; }
    set protocol(v) { this._set("protocol", v); }
    get hostname() { return this._p[2]; }
    set hostname(v) { this._set("hostname", v); }
    get port() { return this._p[3]; }
    set port(v) { this._set("port", v); }
    get host() { return this._p[4]; }
    set host(v) { this._set("host", v); }
    get pathname() { return this._p[5]; }
    set pathname(v) { this._set("pathname", v); }
    get search() { return this._p[6]; }
    set search(v) { this._set("search", v); this._sync(); }
    get hash() { return this._p[7]; }
    set hash(v) { this._set("hash", v); }
    get origin() { return this._p[8]; }
    get username() { return this._p[9]; }
    get password() { return this._p[10]; }
    get searchParams() {
      if (!this._sp) this._sp = new URLSearchParams(this._p[6], (query) => this._set("search", query));
      return this._sp;
    }
    toString() { return this._p[0]; }
    toJSON() { return this._p[0]; }
  }
  g.URL = URL;
  g.URLSearchParams = URLSearchParams;

  // D100: `customElements`. Defining a name makes every element with that tag, now or created later, take the
  // class's prototype, and calls `connectedCallback` once on those already in the document. The class's
  // constructor is never run (an element here is a wrapper over a node, not something `new` builds), and
  // `attributeChangedCallback` and `disconnectedCallback` are never called.
  g.customElements = {
    define(name, ctor) {
      name = String(name);
      if (!/^[a-z][a-z0-9._]*-[a-z0-9._-]*$/.test(name)) throw new SyntaxError("invalid custom element name " + name);
      if (typeof ctor !== "function") throw new TypeError("the constructor is not a function");
      if (ce.has(name)) throw new Error("custom element already defined: " + name);
      if (!HTMLElement.prototype.isPrototypeOf(ctor.prototype)) throw new TypeError("the class must extend HTMLElement");
      ce.set(name, ctor);
      for (const el of document.querySelectorAll(name)) {
        Object.setPrototypeOf(el, ctor.prototype);
        if (typeof el.connectedCallback === "function") {
          try { el.connectedCallback(); } catch (e) { n.err("connectedCallback", errText(e)); }
        }
      }
      for (const resolve of ceWaiting.get(name) ?? []) resolve(ctor);
      ceWaiting.delete(name);
    },
    get(name) { return ce.get(String(name)); },
    whenDefined(name) {
      name = String(name);
      if (ce.has(name)) return Promise.resolve(ce.get(name));
      return new Promise((resolve) => {
        if (!ceWaiting.has(name)) ceWaiting.set(name, []);
        ceWaiting.get(name).push(resolve);
      });
    },
  };

  // F013 (D90): `window.matchMedia`, the query mozilla.org's animation module builds `allowsMotion`
  // from. `matches` asks the native each time, so a scheme the shell changes later is seen.
  class MediaQueryList {
    constructor(media) {
      this.media = String(media);
      this.onchange = null;
      this._l = [];
    }
    get matches() { return n.mediaMatches(this.media); }
    addEventListener(type, fn) {
      if (type === "change" && typeof fn === "function" && this._l.indexOf(fn) < 0) this._l.push(fn);
    }
    removeEventListener(type, fn) {
      const i = this._l.indexOf(fn);
      if (type === "change" && i >= 0) this._l.splice(i, 1);
    }
    addListener(fn) { this.addEventListener("change", fn); }
    removeListener(fn) { this.removeEventListener("change", fn); }
    dispatchEvent() { return true; }
  }
  g.MediaQueryList = MediaQueryList;
  g.matchMedia = (query) => new MediaQueryList(query);

  // --- fetch: the request runs on a Rust thread and the promise settles when the event loop polls for
  // it (`Js::poll_fetches`), so a page never blocks the UI on the network. Same origin only for now; a
  // refusal is a rejected promise, like a network failure.
  class Headers {
    constructor(pairs) {
      this._m = new Map();
      for (let i = 0; i + 1 < pairs.length; i += 2) {
        const k = String(pairs[i]).toLowerCase();
        const v = String(pairs[i + 1]);
        this._m.set(k, this._m.has(k) ? this._m.get(k) + ", " + v : v);
      }
    }
    get(n) { const v = this._m.get(String(n).toLowerCase()); return v === undefined ? null : v; }
    has(n) { return this._m.has(String(n).toLowerCase()); }
    forEach(fn, self) { for (const [k, v] of this._m) fn.call(self, v, k, this); }
    keys() { return Array.from(this._m.keys()); }
    values() { return Array.from(this._m.values()); }
    entries() { return Array.from(this._m.entries()); }
  }
  class Response {
    constructor(status, headers, body) {
      this.status = status;
      this.ok = status >= 200 && status < 300;
      this.headers = headers;
      this._body = body;
    }
    text() {
      if (this._body === null) return Promise.reject(new TypeError("body already used"));
      const t = this._body;
      this._body = null;
      return Promise.resolve(t);
    }
    json() { return this.text().then((t) => JSON.parse(t)); }
  }
  const FETCHES = new Map();
  let fetchSeq = 0;
  g.Headers = Headers;
  g.Response = Response;
  g.fetch = (input, init) => {
    const o = init || {};
    const method = String(o.method == null ? "GET" : o.method).toUpperCase();
    const pairs = [];
    if (o.headers && typeof o.headers.forEach === "function") o.headers.forEach((v, k) => pairs.push(String(k), String(v)));
    else if (o.headers) for (const k of Object.keys(o.headers)) pairs.push(k, String(o.headers[k]));
    const body = o.body == null ? null : String(o.body);
    return new Promise((resolve, reject) => {
      const id = ++fetchSeq;
      let refused;
      try { refused = n.fetchStart(id, String(input), method, pairs, body); }
      catch (e) { reject(e); return; }
      if (refused != null) { reject(new TypeError(String(refused))); return; }
      FETCHES.set(id, { resolve, reject });
    });
  };

  // --- XMLHttpRequest: asynchronous only, text responses only, on top of `fetch` (so same-origin, the
  // forbidden-header filter, the method list and the in-flight cap are fetch's, and a refusal is a network
  // error). The three readyStates after `send` fire together when the response lands, since fetch hands
  // the whole response over at once. `abort()` cannot cancel the request in flight, only ignore its result.
  const STATUS_TEXT = {
    200: "OK", 201: "Created", 202: "Accepted", 204: "No Content", 206: "Partial Content",
    301: "Moved Permanently", 302: "Found", 303: "See Other", 304: "Not Modified", 307: "Temporary Redirect",
    308: "Permanent Redirect", 400: "Bad Request", 401: "Unauthorized", 403: "Forbidden", 404: "Not Found",
    405: "Method Not Allowed", 408: "Request Timeout", 409: "Conflict", 410: "Gone", 413: "Payload Too Large",
    418: "I'm a teapot", 429: "Too Many Requests", 500: "Internal Server Error", 501: "Not Implemented",
    502: "Bad Gateway", 503: "Service Unavailable", 504: "Gateway Timeout",
  };
  class XMLHttpRequest {
    constructor() {
      this.readyState = 0;
      this.status = 0;
      this.statusText = "";
      this.responseText = "";
      this.response = "";
      this.responseType = "";
      this.withCredentials = false;
      this.timeout = 0;
      this.onreadystatechange = this.onload = this.onerror = this.onabort = this.onloadend = this.onloadstart = null;
      this._l = {};
      this._h = [];
      this._r = null;
      this._sent = false;
      this._gen = 0;
    }
    _fire(type) {
      const ev = { type, target: this, currentTarget: this, preventDefault() {}, stopPropagation() {} };
      const handlers = (this._l[type] || []).slice();
      const on = this["on" + type];
      if (typeof on === "function") handlers.unshift(on);
      for (const fn of handlers) {
        try { fn.call(this, ev); } catch (e) { n.err("XMLHttpRequest " + type + " handler", errText(e)); }
      }
    }
    _state(v) {
      this.readyState = v;
      this._fire("readystatechange");
    }
    addEventListener(type, fn) {
      if (typeof fn !== "function") return;
      const l = this._l[type] || (this._l[type] = []);
      if (l.indexOf(fn) < 0) l.push(fn);
    }
    removeEventListener(type, fn) {
      const l = this._l[type];
      const i = l ? l.indexOf(fn) : -1;
      if (i >= 0) l.splice(i, 1);
    }
    open(method, url, async) {
      if (async === false) {
        const e = new Error("synchronous XMLHttpRequest is not supported");
        e.name = "InvalidAccessError";
        throw e;
      }
      this._gen++;
      this._m = String(method).toUpperCase();
      this._u = String(url);
      this._h = [];
      this._r = null;
      this._sent = false;
      this.status = 0;
      this.statusText = "";
      this.responseText = this.response = "";
      this._state(1);
    }
    setRequestHeader(name, value) {
      if (this.readyState !== 1 || this._sent) {
        const e = new Error("setRequestHeader needs an opened, unsent request");
        e.name = "InvalidStateError";
        throw e;
      }
      this._h.push(String(name), String(value));
    }
    send(body) {
      if (this.readyState !== 1 || this._sent) {
        const e = new Error("send needs an opened, unsent request");
        e.name = "InvalidStateError";
        throw e;
      }
      this._sent = true;
      const gen = this._gen;
      const init = { method: this._m, headers: {} };
      for (let i = 0; i < this._h.length; i += 2) {
        const k = this._h[i];
        init.headers[k] = init.headers[k] === undefined ? this._h[i + 1] : init.headers[k] + ", " + this._h[i + 1];
      }
      if (body != null && this._m !== "GET" && this._m !== "HEAD") init.body = String(body);
      this._fire("loadstart");
      g.fetch(this._u, init).then(
        (r) => r.text().then((t) => {
          if (gen !== this._gen) return;
          this._r = r;
          this.status = r.status;
          this.statusText = STATUS_TEXT[r.status] || "";
          this._state(2);
          this._state(3);
          this.responseText = this.response = t;
          this._state(4);
          this._fire("load");
          this._fire("loadend");
        }),
        () => {
          if (gen !== this._gen) return;
          this.status = 0;
          this._state(4);
          this._fire("error");
          this._fire("loadend");
        }
      );
    }
    abort() {
      const pending = this._sent && this.readyState !== 4;
      this._gen++;
      this._sent = false;
      if (pending) {
        this.status = 0;
        this._state(4);
        this._fire("abort");
        this._fire("loadend");
      }
      this.readyState = 0;
    }
    getResponseHeader(name) {
      return this._r ? this._r.headers.get(String(name)) : null;
    }
    getAllResponseHeaders() {
      if (!this._r) return "";
      let out = "";
      this._r.headers.forEach((v, k) => { out += k + ": " + v + "\r\n"; });
      return out;
    }
    overrideMimeType() {}
  }
  XMLHttpRequest.UNSENT = 0;
  XMLHttpRequest.OPENED = 1;
  XMLHttpRequest.HEADERS_RECEIVED = 2;
  XMLHttpRequest.LOADING = 3;
  XMLHttpRequest.DONE = 4;
  g.XMLHttpRequest = XMLHttpRequest;

  // --- timers: a list scanned for the earliest (due, seq); the shell calls tick() from its event loop ---
  let seq = 0;
  let timers = [];
  const addTimer = (fn, delay, repeat, args) => {
    if (typeof fn !== "function") return 0;
    delay = Math.max(Number(delay) || 0, 0);
    const t = { id: ++seq, fn, args, due: n.now() + delay, every: repeat ? Math.max(delay, 4) : 0 };
    timers.push(t);
    return t.id;
  };
  const clear = (id) => { timers = timers.filter((t) => t.id !== id); };
  g.setTimeout = (fn, d, ...a) => addTimer(fn, d, false, a);
  g.setInterval = (fn, d, ...a) => addTimer(fn, d, true, a);
  g.clearTimeout = g.clearInterval = g.cancelAnimationFrame = clear;
  g.requestAnimationFrame = (fn) => addTimer((...a) => fn(n.now()), 16, false, []);
  g.queueMicrotask = (fn) => {
    Promise.resolve().then(() => {
      try { fn(); } catch (e) { n.err("microtask", errText(e)); }
    });
  };
  const earliest = () => {
    let b = null;
    for (const t of timers) if (!b || t.due < b.due || (t.due === b.due && t.id < b.id)) b = t;
    return b;
  };
  // Runs timers due at `now`, at most MAX callbacks; only timers due at the start can fire, so a 0 ms
  // interval runs once per tick. Returns how many ran.
  const MAX = 100;

  const run = (type, init, chain, bubbles) => {
    const target = wrap(chain[0]);
    const ev = new Ev(type, Object.assign({ bubbles, target }, init));
    const path = chain.map(wrap);
    if (bubbles) path.push(document, g);
    walk(ev, path);
    return ev;
  };
  Object.defineProperty(g, "__meow", {
    value: {
      fetchDone(init) {
        const p = FETCHES.get(init.id);
        if (!p) return;
        FETCHES.delete(init.id);
        if (init.error != null) p.reject(new TypeError(String(init.error)));
        else p.resolve(new Response(init.status, new Headers(init.headers), init.body == null ? "" : String(init.body)));
      },
      dispatch(init) {
        const { type, bubbles, chain } = init;
        delete init.type; delete init.bubbles; delete init.chain;
        const ev = run(type, init, chain, bubbles);
        // `change` for text fields: fires on blur when the value moved since focus.
        const t = ev.target;
        if (t && t.nodeType === 1 && n.getValue(t._id) != null) {
          if (type === "focus") t._fv = t.value;
          else if (type === "blur" && t._fv !== undefined) {
            const changed = t._fv !== t.value;
            delete t._fv;
            if (changed) run("change", {}, chain, true);
          }
        }
        return (ev.defaultPrevented ? 1 : 0) | (ev._stop ? 2 : 0);
      },
      lifecycle(type) {
        const ev = new Ev(type, { cancelable: false, bubbles: type === "DOMContentLoaded", target: document });
        walk(ev, type === "load" ? [g] : [document, g]);
      },
      tick(now) {
        let ran = 0;
        const start = timers.filter((t) => t.due <= now).sort((a, b) => a.due - b.due || a.id - b.id);
        for (const t of start) {
          if (ran >= MAX) break;
          if (!timers.includes(t)) continue; // cleared by an earlier callback
          if (t.every) t.due = Math.max(n.now(), now) + t.every;
          else clear(t.id);
          ran++;
          n.budget();
          try { t.fn(...t.args); } catch (e) { n.err("timer callback", errText(e)); }
        }
        return ran;
      },
      next() {
        const t = earliest();
        return t ? t.due : null;
      },
    },
  });
})
