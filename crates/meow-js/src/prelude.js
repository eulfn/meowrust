// The DOM surface over the native `n` functions (node ids in, node ids out). Wrappers are cached per id so
// `getElementById("a") === getElementById("a")`. A native call on a dead id throws, which is the stale handle.
// Events, timers and `__meow` (the host object the Rust side calls) live here too (D27).
(function (n, g) {
  const cache = new Map();
  const kebab = (s) => s.replace(/[A-Z]/g, (m) => "-" + m.toLowerCase());
  const wrap = (id) => {
    if (id == null) return null;
    let e = cache.get(id);
    if (!e) cache.set(id, (e = n.kind(id) === 3 ? new Text(id) : new Element(id)));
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
    let h = t["on" + ev.type];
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
    constructor(id) { this._id = id; }
    get parentNode() {
      const p = n.parent(this._id);
      if (p != null) return wrap(p);
      return this === document.documentElement ? document : null;
    }
    get parentElement() { const p = n.parent(this._id); return p == null ? null : wrap(p); }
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
    removeChild(c) { n.remove(this._id, idOf(c)); return c; }
    querySelector(s) { return wrap(n.queryIn(this._id, String(s))); }
    querySelectorAll(s) { return n.queryAllIn(this._id, String(s)).map(wrap); }
  }
  const document = {
    nodeType: 9,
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
    get location() { return g.location; },
  };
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
        load();
        k = String(k);
        v = String(v);
        const had = data.has(k);
        const old = data.get(k);
        data.set(k, v);
        const text = persistent ? snapshot() : "";
        // The per-origin quota is the map's own bytes; the total across every origin is the native's,
        // asked here so a refusal is a QuotaExceededError like the per-origin one (S13/D74).
        if (bytes() > QUOTA || (persistent && !n.storeFits(text.length))) {
          if (had) data.set(k, old);
          else data.delete(k);
          const e = new Error("the storage quota has been exceeded");
          e.name = "QuotaExceededError";
          throw e;
        }
        if (persistent) n.storeSave(text);
      },
      removeItem: (k) => {
        load();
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
  g.location = {
    get href() { return n.getHref(); },
    set href(v) { n.navigate(String(v)); },
    assign(v) { n.navigate(String(v)); },
    toString() { return n.getHref(); },
  };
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
