// The DOM surface over the native `n` functions (node ids in, node ids out). Wrappers are cached per id so
// `getElementById("a") === getElementById("a")`. A native call on a dead id throws, which is the stale handle.
(function (n, g) {
  const cache = new Map();
  const kebab = (s) => s.replace(/[A-Z]/g, (m) => "-" + m.toLowerCase());
  const wrap = (id) => {
    if (id == null) return null;
    let e = cache.get(id);
    if (!e) cache.set(id, (e = new Element(id)));
    return e;
  };
  const idOf = (e) => {
    if (!(e instanceof Element)) throw new TypeError("argument is not an Element");
    return e._id;
  };
  class Element {
    constructor(id) {
      this._id = id;
      this.style = new Proxy({}, {
        set(_, p, v) { n.setStyle(id, kebab(String(p)), String(v)); return true; },
      });
    }
    get tagName() { return n.tag(this._id).toUpperCase(); }
    get textContent() { return n.getText(this._id); }
    set textContent(v) { n.setText(this._id, String(v)); }
    set innerHTML(v) { n.setHtml(this._id, String(v)); }
    getAttribute(name) { return n.getAttr(this._id, String(name)) ?? null; }
    setAttribute(name, v) { n.setAttr(this._id, String(name), String(v)); }
    appendChild(c) { n.append(this._id, idOf(c)); return c; }
    removeChild(c) { n.remove(this._id, idOf(c)); return c; }
  }
  const document = {
    getElementById: (id) => wrap(n.byId(String(id))),
    querySelector: (s) => wrap(n.query(String(s))),
    querySelectorAll: (s) => n.queryAll(String(s)).map(wrap),
    createElement: (t) => wrap(n.create(String(t))),
    get body() { return wrap(n.query("body")); },
    get title() { return n.getTitle(); },
    set title(v) { n.setTitle(String(v)); },
  };
  const fmt = (a) => a.map((x) => { try { return String(x); } catch (_) { return "?"; } }).join(" ");
  g.document = document;
  g.window = g;
  g.console = {
    log: (...a) => n.log("log", fmt(a)),
    info: (...a) => n.log("log", fmt(a)),
    warn: (...a) => n.log("warn", fmt(a)),
    error: (...a) => n.log("error", fmt(a)),
  };
})
