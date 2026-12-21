// The DOM surface over the native `n` functions (node ids in, node ids out). Wrappers are cached per id so
// `getElementById("a") === getElementById("a")`. A native call on a dead id throws, which is the stale handle.
// Events, timers and `__meow` (the host object the Rust side calls) live here too (D27).
(function (n, g, evalPolicyRefused) {
  const cache = new Map(); // bounded: one entry per wrapped node id, and DOM_NODES (200 000) caps the node table.
  // D100: `customElements`' registry, name -> the page's class, and the `whenDefined` promises still waiting.
  // bounded: one entry per name a define() registered; a repeat throws, and MEMORY_LIMIT (64 MiB) ends a define loop.
  const ce = new Map();
  // bounded: a name's list is deleted when its define() lands; MEMORY_LIMIT (64 MiB) ends a page that only asks.
  const ceWaiting = new Map();
  // bounded: keyed weakly by the defined class; the names one class observes, lowercased, read once at define.
  const ceObserved = new WeakMap();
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
  // bounded: constant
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

  // `DOMRect` (Geometry Interfaces): what `getBoundingClientRect` returns. `top`/`left` are the
  // smaller edge and `right`/`bottom` the larger, so a negative width still reads the right way round.
  class DOMRectReadOnly {
    constructor(x = 0, y = 0, width = 0, height = 0) {
      this._x = +x; this._y = +y; this._w = +width; this._h = +height;
    }
    static fromRect(r = {}) { return new this(r.x, r.y, r.width, r.height); }
    get x() { return this._x; }
    get y() { return this._y; }
    get width() { return this._w; }
    get height() { return this._h; }
    get top() { return Math.min(this._y, this._y + this._h); }
    get bottom() { return Math.max(this._y, this._y + this._h); }
    get left() { return Math.min(this._x, this._x + this._w); }
    get right() { return Math.max(this._x, this._x + this._w); }
    toJSON() {
      return { x: this.x, y: this.y, width: this.width, height: this.height,
        top: this.top, right: this.right, bottom: this.bottom, left: this.left };
    }
  }
  class DOMRect extends DOMRectReadOnly {
    get x() { return this._x; }
    set x(v) { this._x = +v; }
    get y() { return this._y; }
    set y(v) { this._y = +v; }
    get width() { return this._w; }
    set width(v) { this._w = +v; }
    get height() { return this._h; }
    set height(v) { this._h = +v; }
  }
  const domRect = (x, y, w, h) => new DOMRect(x, y, w, h);

  // Whether the page's tab is the one on screen, as the shell last said, and whether the page has
  // started to unload; `document.hidden` reads both.
  let pageVisible = true;
  let leaving = false;
  // The tag interfaces an element is wrapped in (filled where the classes are made, below).
  // bounded: constant
  const TAG_INTERFACES = new Map();
  const wrap = (id) => {
    if (id == null) return null;
    let e = cache.get(id);
    if (!e) {
      let def;
      if (n.kind(id) === 3) e = new Text(id, NODE_TOKEN);
      else if (n.kind(id) === 8) e = new Comment(id, NODE_TOKEN);
      else {
        const tag = n.tag(id);
        e = tag === "link" ? new HTMLLinkElement(id, NODE_TOKEN)
          : tag === "script" ? new HTMLScriptElement(id, NODE_TOKEN)
          : new (TAG_INTERFACES.get(tag) ?? HTMLElement)(id, NODE_TOKEN);
        def = ce.get(tag);
      }
      // The name comes from the built-in class, before a custom element's prototype goes in: the
      // page's class may define `static get name()`, and one that reaches its own node would wrap
      // that node again, before the cache below holds it, until the stack runs out.
      const builtinName = e.constructor.name;
      if (def) Object.setPrototypeOf(e, def.prototype);
      e = watch(e, builtinName);
      cache.set(id, e);
      // After the cache, never before: a constructor that reaches its own node (`getElementById`,
      // `querySelectorAll`) must get this wrapper, which `ceClass` skips, or it builds a second one and
      // runs itself again until the stack runs out.
      if (def) constructElement(e, def);
    }
    return e;
  };
  const idOf = (e) => {
    if (!(e instanceof Node)) throw new TypeError("argument is not a Node");
    return e._id;
  };
  const errText = (e) => { try { return String(e); } catch (_) { return "unprintable exception"; } };

  // D100 also runs a custom element's constructor, once per element: a field or an arrow member it
  // assigns is what `connectedCallback` reads, and `new` cannot build an element here (the element is
  // a wrapper over a node). The constructor runs on a thin object whose prototype is the element —
  // `Reflect.construct` with a `new.target` whose prototype that is, so `super()` resolves through
  // `HTMLElement`'s tokenless branch — and the members it leaves are forwarded onto the element, so a
  // closure that writes `this.hits` advances where the element reads it. A constructor that throws is
  // logged once and the element stays usable; one that returns another object is refused the same way.
  // The class each upgraded element was constructed with: the attribute reaction and the removal
  // walk look the class's observed list up through it.
  const ceClass = new WeakMap();
  let constructing = null;
  const constructElement = (el, ctor) => {
    if (ceClass.has(el)) return;
    // Marked before the run: a constructor that creates another element of its own class must not
    // construct that element's ancestor again, and the node budget bounds how many it can create.
    ceClass.set(el, ctor);
    const newTarget = function () {};
    newTarget.prototype = el;
    const outer = constructing;
    constructing = el;
    let made;
    try {
      made = Reflect.construct(ctor, [], newTarget);
    } catch (e) {
      n.err("custom element constructor", errText(e));
      return;
    } finally {
      constructing = outer;
    }
    if (made === null || typeof made !== "object" || Object.getPrototypeOf(made) !== el) {
      n.err("custom element constructor", "the constructor returned another object");
      return;
    }
    // Forward what the constructor left on its object; an accessor pair keeps the closure's writes and
    // the element's reads on one value.
    for (const key of Reflect.ownKeys(made)) {
      const desc = Object.getOwnPropertyDescriptor(made, key);
      if (desc === undefined) continue;
      try {
        if ("value" in desc) {
          Object.defineProperty(el, key, {
            get: () => made[key],
            set: (v) => { made[key] = v; },
            enumerable: desc.enumerable,
            configurable: true,
          });
        } else {
          Object.defineProperty(el, key, { ...desc, configurable: true });
        }
      } catch (_) {
        // A sealed or frozen element keeps its own members; the constructor's object still has this one.
      }
    }
  };

  // --- the window's `error` event (D166's bounded log line is what no page handler took) ---
  // A throw from a script (the Rust side calls `__meow.error`), a handler or a timer callback is
  // reported to the page: the legacy `window.onerror(message, source, line, col, error)` first — it
  // is not an event listener, and returning true handles the error, per HTML's legacy handling — then
  // the `error` event on window, cancelable, whose `preventDefault` handles it too. A handler that
  // throws while reporting is logged, never reported again: a page's own crash reporter cannot
  // recurse.
  let inError = false;
  const handleError = (message, source, line, col, error) => {
    inError = true;
    try {
      const h = g.onerror;
      if (typeof h === "function") {
        try {
          if (h.call(g, message, source, line, col, error) === true) return true;
        } catch (e) {
          n.err("onerror handler", errText(e));
        }
      }
      const ev = new Ev("error", {
        cancelable: true,
        target: g,
        message,
        filename: source,
        lineno: line,
        colno: col,
        error,
      });
      walk(ev, [g]);
      return ev.defaultPrevented;
    } catch (_) {
      // A spent budget can throw from any call above; no listener could run, so the caller's log
      // line is the report.
      return false;
    } finally {
      inError = false;
    }
  };
  const reportError = (what, message, source, line, error) => {
    // A page with no budget left cannot run a handler: the log line is the report, without a call
    // the interrupt could cut (a spent timer budget is exactly when an interval keeps throwing).
    if (inError || !n.hasBudget()) {
      n.err(what, message);
      return;
    }
    let handled = false;
    try {
      handled = handleError(message, source, line, 0, error);
    } catch (_) {
      handled = false;
    }
    if (!handled) n.err(what, message);
  };

  // --- listeners (shared by elements, document, window) ---
  // The third argument is a boolean (capture) or an options object. The same function added for
  // capture and for bubble is two listeners, so removing one leaves the other.
  const captureOf = (o) => (typeof o === "boolean" ? o : !!(o && typeof o === "object" && o.capture));
  const ET = {
    addEventListener(t, f, o) {
      if (typeof f !== "function" && !(f && typeof f.handleEvent === "function")) return;
      const opts = o && typeof o === "object" ? o : {};
      const signal = opts.signal;
      if (signal && signal.aborted) return;
      const capture = captureOf(o);
      t = String(t);
      const a = ((this._l ??= {})[t] ??= []);
      if (a.some((x) => x.f === f && x.capture === capture)) return;
      a.push({ f, once: !!opts.once, capture, passive: !!opts.passive });
      // An aborted signal takes the listener off; `once` so the signal does not keep a closure per
      // listener it already removed.
      if (signal && typeof signal.addEventListener === "function") {
        signal.addEventListener("abort", () => ET.removeEventListener.call(this, t, f, capture), { once: true });
      }
    },
    removeEventListener(t, f, o) {
      const capture = captureOf(o);
      const a = this._l && this._l[String(t)];
      const i = a ? a.findIndex((x) => x.f === f && x.capture === capture) : -1;
      if (i < 0) return;
      // A dispatch already under way holds its own copy of the list: the flag keeps it from calling
      // a listener removed by an earlier one.
      a[i].removed = true;
      a.splice(i, 1);
    },
    dispatchEvent(ev) {
      ev.target = ev.target || this;
      walk(ev, propagationPath(this), ev.bubbles);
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
      // `isTrusted` is the flag security code uses to tell the user's own event from a script's: a
      // browser's is an own, enumerable, unforgeable `false`, so neither an init member nor a later
      // write nor `delete` may claim otherwise. (Redefining a property that the init copy already
      // made keeps its attributes, so they are all named here.)
      Object.defineProperty(this, "isTrusted", {
        value: false,
        writable: false,
        enumerable: true,
        configurable: false,
      });
      this._stop = this._imm = false;
      this.eventPhase = 0;
    }
    preventDefault() { if (this.cancelable && !this._passive) this.defaultPrevented = true; }
    // The nodes the event visits, target first, while it is being dispatched; empty before and after.
    composedPath() { return this._path ? this._path.slice() : []; }
    stopPropagation() { this._stop = true; }
    stopImmediatePropagation() { this._stop = this._imm = true; }
    // For `document.createEvent("Event")`; a browser's createEvent returns an uninitialized event.
    initEvent(type, bubbles, cancelable) {
      this.type = String(type);
      this.bubbles = !!bubbles;
      this.cancelable = cancelable === undefined ? false : !!cancelable;
    }
  }
  // `createEvent`'s table: a function, because the classes it names are declared further down.
  const eventInterface = (name) => {
    switch (name) {
      case "event": case "events": case "htmlevents": case "svgevents": return Ev;
      case "uievent": case "uievents": return UIEvent;
      case "mouseevent": case "mouseevents": return MouseEvent;
      case "keyboardevent": return KeyboardEvent;
      case "focusevent": return FocusEvent;
      case "customevent": return CustomEvent;
      case "messageevent": return MessageEvent;
      case "storageevent": return StorageEvent;
      default: return null;
    }
  };
  // The `eventPhase` values, on the interface and on every event.
  for (const [k, v] of [["NONE", 0], ["CAPTURING_PHASE", 1], ["AT_TARGET", 2], ["BUBBLING_PHASE", 3]]) {
    Object.defineProperty(Ev, k, { value: v, enumerable: true });
    Object.defineProperty(Ev.prototype, k, { value: v, enumerable: true });
  }
  // CSP3: a `script-src` list without `'unsafe-eval'` refuses every string-to-code path — `eval`, the
  // `Function` constructors of each function kind, and a timer given a string. QuickJS gives the
  // embedder no eval hook, so the engine tells this prelude at setup, before any page script, whether
  // the policy allows eval; `refuseEval` then swaps `eval` and the global `Function` for refusing
  // values and each kind's `prototype.constructor` for one. The global `Function` keeps the real
  // `Function.prototype`, so a bundle that reads `Function.prototype.call`/`bind` or writes to the
  // prototype still loads.
  // The real constructors stay in this closure: `realFunction` compiles the inline `on…=` handlers
  // below, which are inline script judged by `'unsafe-inline'`, not eval. No page path reaches them —
  // `Reflect.construct` constructs the value it is handed, and every `.constructor` a function,
  // object, array or class exposes is the thrower.
  const realFunction = Function;
  // A plain `function`, not an arrow: `new Function(...)` constructs this value, and a constructed
  // arrow throws TypeError before its body — an EvalError is what both forms must raise. Strict mode
  // forbids the expression name `eval`, so the name is set for the pages that sniff it.
  const evalRefusal = function () {
    throw new EvalError("eval is refused by the page's Content-Security-Policy");
  };
  Object.defineProperty(evalRefusal, "name", { value: "eval" });
  // The global `Function` is a thrower with Function's shape: its prototype is the real one, so
  // `Function.prototype.call`/`bind`, `instanceof Function` and prototype writes behave as before and
  // only a call throws.
  const functionRefusal = function Function() {
    throw new EvalError("eval is refused by the page's Content-Security-Policy");
  };
  Object.defineProperty(functionRefusal, "prototype", {
    value: realFunction.prototype,
    writable: false,
    enumerable: false,
    configurable: false,
  });
  // bounded: four constructor objects, whatever the page does.
  const refusableKinds = [realFunction];
  for (const kind of [async function () {}, function* () {}, async function* () {}]) {
    refusableKinds.push(Object.getPrototypeOf(kind).constructor);
  }
  let evalRefused = false;
  const refuseEval = () => {
    if (evalRefused) return;
    evalRefused = true;
    g.eval = evalRefusal;
    g.Function = functionRefusal;
    // A function kind's `prototype.constructor` is non-writable (as the spec makes it), so it is
    // replaced rather than assigned; it is configurable, which is what lets this build take it away.
    for (const kind of refusableKinds) {
      Object.defineProperty(kind.prototype, "constructor", {
        value: kind === realFunction ? functionRefusal : evalRefusal,
        writable: true,
        configurable: true,
      });
    }
  };
  // The engine's answer arrives at setup, before any page script runs: `true` keeps the string-to-code
  // paths refused, `false` leaves the engine's own eval in place. The switch stays in this closure —
  // `__meow` carries no handle to it — so a page can only read the refusal, never lift it.
  if (evalPolicyRefused) refuseEval();
  // An inline `onclick="..."` becomes a function once per (element, source). It is inline script: a
  // policy without 'unsafe-inline' (and a handler can carry no nonce) refuses it, so nothing compiles.
  const attrHandler = (el, type) => {
    if (!n.inlineHandlersAllowed()) return null;
    const src = n.getAttr(el._id, "on" + type);
    if (src == null) return null;
    const c = (el._ah ??= {})[type];
    if (c && c.src === src) return c.fn;
    let fn = null;
    try { fn = realFunction("event", src); } catch (e) { n.err("on" + type + " attribute", errText(e)); }
    el._ah[type] = { src, fn };
    return fn;
  };
  // Runs `t`'s listeners for one phase: 1 capture listeners only, 3 the bubbling ones (the `onX`
  // handler is one of them), 2 at the target all of them, capture listeners first.
  const invoke = (t, ev, phase) => {
    ev.currentTarget = t;
    ev.eventPhase = phase;
    const calls = [];
    const a = t._l && t._l[ev.type];
    if (a && phase !== 3) for (const c of a) if (c.capture) calls.push(c);
    if (phase !== 1) {
      // `hasOwnProperty` so the read-watch proxy does not report a missing `onX` handler (D78).
      let h = Object.prototype.hasOwnProperty.call(t, "on" + ev.type) ? t["on" + ev.type] : undefined;
      // `window.onerror` is not this event's handler: `handleError` calls it with its own arguments.
      if (t === g && ev.type === "error") h = undefined;
      if (typeof h !== "function" && t instanceof Element) h = attrHandler(t, ev.type);
      if (typeof h === "function") calls.push({ f: h, prop: true });
      if (a) for (const c of a) if (!c.capture) calls.push(c);
    }
    for (const c of calls) {
      if (ev._imm) break;
      if (c.removed) continue;
      n.budget();
      try {
        if (c.once) ET.removeEventListener.call(t, ev.type, c.f, c.capture);
        ev._passive = !!c.passive;
        const r = typeof c.f === "function" ? c.f.call(t, ev) : c.f.handleEvent(ev);
        ev._passive = false;
        if (c.prop && r === false) ev.preventDefault();
      } catch (e) {
        ev._passive = false;
        reportError(ev.type + " handler", errText(e), undefined, undefined, e);
      }
    }
  };
  // Dispatches along `path` (target first, then its ancestors outward): the capture phase from the
  // outermost entry down to the target's parent, the target, then — when `bubbles` — the bubbling
  // phase back out. A caller that names an explicit list of targets (`[document, window]` for a page
  // lifecycle event) keeps the default, so each of them still hears the event.
  const walk = (ev, path, bubbles = true) => {
    ev._path = path;
    for (let i = path.length - 1; i >= 1 && !ev._stop; i -= 1) invoke(path[i], ev, 1);
    if (path.length && !ev._stop) invoke(path[0], ev, 2);
    if (bubbles) for (let i = 1; i < path.length && !ev._stop; i += 1) invoke(path[i], ev, 3);
    ev._path = null;
    ev.eventPhase = 0;
    ev.currentTarget = null;
  };
  // Where an event dispatched at `t` travels: a node's ancestors, then the window once the walk
  // reaches the document; the window and any other target only themselves.
  const propagationPath = (t) => {
    if (t === g || !(t instanceof Node || t === document)) return [t];
    const p = pathOf(t);
    if (p[p.length - 1] === document) p.push(g);
    return p;
  };
  const pathOf = (t) => {
    const p = [];
    for (let e = t; e; e = e.parentNode) p.push(e);
    return p;
  };

  // `EventTarget` is the root of every node's chain, as in a browser: a page that patches
  // `EventTarget.prototype.addEventListener` (an instrumentation or zone library does) reaches every
  // node's listeners, and `new EventTarget()` is the standalone emitter libraries subclass. Its members
  // are the shared `ET` table; an emitter has no parent, so its dispatch reaches itself alone.
  class EventTarget {
    constructor() { this._l = {}; }
  }
  Object.assign(EventTarget.prototype, ET);

  const NODE_TOKEN = {};
  class Node extends EventTarget {
    constructor(id, token) {
      // Only `wrap` holds this token: a page's `new Element(5)` must not build a second wrapper for a
      // node the cache already owns (identity, listeners and shadow state would fork).
      if (token !== NODE_TOKEN) throw new TypeError("Illegal constructor");
      super();
      this._id = id;
    }
    // The document every node here belongs to. It is a plain object, not a Node wrapper, so there is
    // no document node to walk up to and both elements and text nodes answer with it directly.
    get ownerDocument() { return document; }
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
    _kids() { return nodeList(this.nodeType === 1 ? n.kids(this._id).map(wrap) : []); }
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
    // `contains` (alpha item 8): true for the node itself and every ancestor's match; a detached
    // subtree only contains itself.
    contains(node) {
      for (let e = node; e; e = e.parentNode) if (e === this) return true;
      return false;
    }
    hasChildNodes() { return this.childNodes.length > 0; }
    getRootNode() {
      let root = this;
      for (let p = root.parentNode; p; p = p.parentNode) root = p;
      return root;
    }
    get isConnected() { return this.getRootNode() === document; }
    // `cloneNode` (KNOWN_ISSUES): a shallow clone is the element's tag and every attribute — class,
    // style and data-* live there — or a text node's data; a deep one adds the children in document
    // order, so its `innerHTML` reads the same. The clone has no parent, and a script made this way
    // is created untracked, so it never runs (a script from `innerHTML` never runs either). A
    // document clone is out of scope and answers null.
    cloneNode(deep) {
      if (this.nodeType === 3) return document.createTextNode(this.data);
      // A comment clones by data; without this, a deep clone's `appendChild(null)` threw and took a
      // template library's whole subtree with it.
      if (this.nodeType === 8) return document.createComment(this.data);
      // A fragment clones into a fresh fragment with its children copied; without this, importNode
      // answered null and the copy was lost.
      if (this.nodeType === 11) {
        const copy = document.createDocumentFragment();
        if (deep) for (const k of this.childNodes) copy.appendChild(k.cloneNode(true));
        return copy;
      }
      if (this.nodeType !== 1) return null;
      const copy = wrap(n.create(n.tag(this._id), false));
      for (const name of n.attrNames(this._id)) {
        const value = n.getAttr(this._id, name);
        copy.setAttribute(name, value == null ? "" : value);
      }
      if (deep) for (const k of this.childNodes) copy.appendChild(k.cloneNode(true));
      return copy;
    }
    // `compareDocumentPosition` (DOM): the bits of `other` relative to this node. DISCONNECTED (1)
    // when they are not in one tree, other PRECEDING (2) or FOLLOWING (4) this, and CONTAINS (8) when
    // other is this node's ancestor / CONTAINED_BY (16) when it is a descendant.
    compareDocumentPosition(other) {
      if (!(other instanceof Node)) throw new TypeError("compareDocumentPosition: argument is not a Node");
      if (other._id === this._id) return 0;
      const mine = pathOf(this);
      const theirs = pathOf(other);
      if (mine[mine.length - 1] !== theirs[theirs.length - 1]) return 1;
      if (mine.includes(other)) return 2 | 8;
      if (theirs.includes(this)) return 4 | 16;
      // Distinct branches of one tree: the child of the common ancestor on each path decides.
      let i = mine.length - 1;
      let j = theirs.length - 1;
      while (mine[i - 1] === theirs[j - 1]) {
        i -= 1;
        j -= 1;
      }
      const children = mine[i].childNodes;
      return children.indexOf(theirs[j - 1]) > children.indexOf(mine[i - 1]) ? 4 : 2;
    }
    // `isSameNode`: true only for this very node, so a handle read twice, a list entry and the
    // element itself agree; a clone, a nested node and a detached twin from `DOMParser` do not.
    // The `wrap` cache holds one wrapper per engine id, so wrapper identity is node identity — one
    // comparison, no tree walk — and a null, undefined or other non-node argument answers false
    // rather than throwing.
    isSameNode(other) {
      return other === this;
    }
    // `isEqualNode`: node type, tag (case-insensitive), every attribute name/value and the children,
    // recursively; text nodes by data. A null, document or other non-node argument is false.
    isEqualNode(other) {
      if (!(other instanceof Node)) return false;
      if (other._id === this._id) return true;
      if (this.nodeType !== other.nodeType) return false;
      const a = this._id;
      const b = other._id;
      if (this.nodeType === 3) return n.getText(a) === n.getText(b);
      // A comment is equal by its data, so two cloned subtrees that hold one still compare equal.
      if (this.nodeType === 8) return n.getText(a) === n.getText(b);
      if (this.nodeType !== 1) return false;
      if (n.tag(a).toLowerCase() !== n.tag(b).toLowerCase()) return false;
      const names = n.attrNames(a);
      if (names.length !== n.attrNames(b).length) return false;
      for (const name of names) if (n.getAttr(a, name) !== n.getAttr(b, name)) return false;
      const ak = n.kids(a);
      const bk = n.kids(b);
      if (ak.length !== bk.length) return false;
      for (let i = 0; i < ak.length; i += 1) {
        if (!wrap(ak[i]).isEqualNode(wrap(bk[i]))) return false;
      }
      return true;
    }
    // `normalize()`: each run of adjacent text children becomes one text node (the first keeps the
    // concatenation), an empty text node goes, and element children keep their place. Text is read
    // and written through the same natives `data`/`textContent` use, and nodes leave through `n.remove`.
    normalize() {
      for (let i = 0; i < this.childNodes.length; ) {
        const child = this.childNodes[i];
        if (child.nodeType === 1) {
          child.normalize();
          i += 1;
          continue;
        }
        if (child.nodeType !== 3) {
          i += 1;
          continue;
        }
        let text = child.data;
        const merged = [];
        for (let next = child.nextSibling; next && next.nodeType === 3; next = next.nextSibling) {
          text += next.data;
          merged.push(next._id);
        }
        if (text === "") {
          n.remove(this._id, child._id);
          continue;
        }
        // The write can be refused (merged text over the budget), so the siblings it replaces are
        // removed only after it: an earlier removal lost their text from the page.
        if (text !== child.data) child.textContent = text;
        for (const id of merged) n.remove(this._id, id);
        i += 1;
      }
    }
  }
  // `CharacterData`: what a text node and a comment share — their text is `data` (and `nodeValue`),
  // read and written through the same natives `textContent` uses, and neither has children.
  class CharacterData extends Node {
    get data() { return this.textContent; }
    set data(v) { this.textContent = v; }
    get nodeValue() { return this.textContent; }
    set nodeValue(v) { this.textContent = v; }
  }
  class Text extends CharacterData {
    constructor(id, token) { super(id, token); }
    get nodeType() { return 3; }
    get nodeName() { return "#text"; }
    // `outerHTML`: a text node's own markup is its escaped text, through the serializer an element's
    // markup goes through.
    get outerHTML() { return n.getOuterHtml(this._id); }
    // `splitText`: the text from `offset` on moves to a new text node right after this one.
    splitText(offset) {
      const data = this.data;
      if (!(offset >= 0 && offset <= data.length)) {
        throw new DOMException("The offset is larger than the text's length.", "IndexSizeError");
      }
      const rest = document.createTextNode(data.slice(offset));
      this.data = data.slice(0, offset);
      const parent = this.parentNode;
      if (parent) parent.insertBefore(rest, this.nextSibling);
      return rest;
    }
  }
  class Comment extends CharacterData {
    constructor(id, token) { super(id, token); }
    get nodeType() { return 8; }
    get nodeName() { return "#comment"; }
  }
  // P2-15: reads parse the `style` attribute the native setters write. The state lives on the proxy
  // target, and these helpers are made once: a closure per element cost seconds in an 8000-node page.
  const styleDecls = (id) => {
    const o = new Map();
    for (const d of (n.getAttr(id, "style") || "").split(";")) {
      const i = d.indexOf(":");
      // Attribute reads keep the raw value, including any priority text.
      if (i > 0) o.set(d.slice(0, i).trim().toLowerCase(), { value: d.slice(i + 1).trim(), priority: "" });
    }
    return o;
  };
  const styleLive = (t) => (t.cur ??= styleDecls(t.id));
  const stylePut = (t, k, value, priority = "") => {
    n.setStyle(t.id, k, value);
    if (value === "") styleLive(t).delete(k);
    else styleLive(t).set(k, { value, priority });
  };
  // The CSS properties a declaration answers `in` for and lists in `for…in`, camelCase as a browser's
  // CSSStyleDeclaration lists them (shorthands and longhands, no vendor prefixes, so a prefix probe
  // such as `"webkitTransform" in style` takes the standard path). Code that builds a wrapper from
  // this listing (the web-animations polyfill) forwards exactly these names to the element.
  // bounded: a fixed literal, never appended to.
  const styleProps = new Set([
    "accentColor", "alignContent", "alignItems", "alignSelf", "all", "animation", "animationDelay",
    "animationDirection", "animationDuration", "animationFillMode", "animationIterationCount",
    "animationName", "animationPlayState", "animationTimingFunction", "appearance", "aspectRatio",
    "backdropFilter", "backfaceVisibility", "background", "backgroundAttachment",
    "backgroundBlendMode", "backgroundClip", "backgroundColor", "backgroundImage", "backgroundOrigin",
    "backgroundPosition", "backgroundPositionX", "backgroundPositionY", "backgroundRepeat",
    "backgroundSize", "blockSize", "border", "borderBlock", "borderBlockColor", "borderBlockEnd",
    "borderBlockStart", "borderBlockStyle", "borderBlockWidth", "borderBottom", "borderBottomColor",
    "borderBottomLeftRadius", "borderBottomRightRadius", "borderBottomStyle", "borderBottomWidth",
    "borderCollapse", "borderColor", "borderImage", "borderImageOutset", "borderImageRepeat",
    "borderImageSlice", "borderImageSource", "borderImageWidth", "borderInline", "borderInlineColor",
    "borderInlineEnd", "borderInlineStart", "borderInlineStyle", "borderInlineWidth", "borderLeft",
    "borderLeftColor", "borderLeftStyle", "borderLeftWidth", "borderRadius", "borderRight",
    "borderRightColor", "borderRightStyle", "borderRightWidth", "borderSpacing", "borderStyle",
    "borderTop", "borderTopColor", "borderTopLeftRadius", "borderTopRightRadius", "borderTopStyle",
    "borderTopWidth", "borderWidth", "bottom", "boxShadow", "boxSizing", "breakAfter", "breakBefore",
    "breakInside", "captionSide", "caretColor", "clear", "clip", "clipPath", "color", "columnCount",
    "columnFill", "columnGap", "columnRule", "columnRuleColor", "columnRuleStyle", "columnRuleWidth",
    "columnSpan", "columnWidth", "columns", "contain", "content", "counterIncrement", "counterReset",
    "cssFloat", "cursor", "direction", "display", "emptyCells", "fill", "fillOpacity", "filter",
    "flex", "flexBasis", "flexDirection", "flexFlow", "flexGrow", "flexShrink", "flexWrap", "float",
    "font", "fontFamily", "fontFeatureSettings", "fontKerning", "fontSize", "fontStretch", "fontStyle",
    "fontVariant", "fontWeight", "gap", "grid", "gridArea", "gridAutoColumns", "gridAutoFlow",
    "gridAutoRows", "gridColumn", "gridColumnEnd", "gridColumnGap", "gridColumnStart", "gridGap",
    "gridRow", "gridRowEnd", "gridRowGap", "gridRowStart", "gridTemplate", "gridTemplateAreas",
    "gridTemplateColumns", "gridTemplateRows", "height", "hyphens", "imageRendering", "inlineSize",
    "inset", "insetBlock", "insetInline", "isolation", "justifyContent", "justifyItems", "justifySelf",
    "left", "letterSpacing", "lineHeight", "listStyle", "listStyleImage", "listStylePosition",
    "listStyleType", "margin", "marginBlock", "marginBlockEnd", "marginBlockStart", "marginBottom",
    "marginInline", "marginInlineEnd", "marginInlineStart", "marginLeft", "marginRight", "marginTop",
    "mask", "maskImage", "maxBlockSize", "maxHeight", "maxInlineSize", "maxWidth", "minBlockSize",
    "minHeight", "minInlineSize", "minWidth", "mixBlendMode", "objectFit", "objectPosition", "offset",
    "opacity", "order", "orphans", "outline", "outlineColor", "outlineOffset", "outlineStyle",
    "outlineWidth", "overflow", "overflowAnchor", "overflowWrap", "overflowX", "overflowY",
    "overscrollBehavior", "padding", "paddingBlock", "paddingBlockEnd", "paddingBlockStart",
    "paddingBottom", "paddingInline", "paddingInlineEnd", "paddingInlineStart", "paddingLeft",
    "paddingRight", "paddingTop", "pageBreakAfter", "pageBreakBefore", "pageBreakInside",
    "perspective", "perspectiveOrigin", "placeContent", "placeItems", "placeSelf", "pointerEvents",
    "position", "quotes", "resize", "right", "rotate", "rowGap", "scale", "scrollBehavior",
    "scrollMargin", "scrollPadding", "scrollSnapAlign", "scrollSnapType", "shapeOutside", "stroke",
    "strokeDasharray", "strokeDashoffset", "strokeLinecap", "strokeLinejoin", "strokeOpacity",
    "strokeWidth", "tabSize", "tableLayout", "textAlign", "textAlignLast", "textDecoration",
    "textDecorationColor", "textDecorationLine", "textDecorationStyle", "textIndent", "textOverflow",
    "textRendering", "textShadow", "textTransform", "textUnderlineOffset", "top", "touchAction",
    "transform", "transformOrigin", "transformStyle", "transition", "transitionDelay",
    "transitionDuration", "transitionProperty", "transitionTimingFunction", "translate", "unicodeBidi",
    "userSelect", "verticalAlign", "visibility", "whiteSpace", "widows", "width", "willChange",
    "wordBreak", "wordSpacing", "wordWrap", "writingMode", "zIndex", "zoom",
  ]);
  // The members of a declaration itself, which `in` also answers for.
  // bounded: a fixed literal, never appended to.
  const styleMembers = new Set([
    "cssText", "length", "parentRule", "getPropertyValue", "getPropertyPriority", "setProperty",
    "removeProperty", "item",
  ]);
  const styleIndex = /^(0|[1-9][0-9]*)$/;
  // The nth declaration's property name, in the order the declarations stand; "" past the end.
  const styleItem = (t, i) => [...styleLive(t).keys()][Number(i)] ?? "";
  // A write to the `style` attribute replaces the element's declarations (Blitz parses the new value
  // afresh), so the remembered copy goes with it and the next read parses the attribute again.
  const styleForget = (el, key) => {
    if (el._styleState && key.toLowerCase() === "style") el._styleState.cur = null;
  };
  const styleHandler = {
    get(t, p) {
      if (typeof p !== "string") return undefined;
      if (p === "cssText") {
        return [...styleLive(t)]
          .map(([k, { value, priority }]) => k + ": " + value + (priority ? " !important" : ""))
          .join("; ");
      }
      if (p === "length") return styleLive(t).size;
      if (p === "item") return (i) => styleItem(t, i);
      if (p === "parentRule") return null;
      if (p === "getPropertyPriority") return (k) => styleLive(t).get(String(k).toLowerCase())?.priority ?? "";
      if (styleIndex.test(p)) return Number(p) < styleLive(t).size ? styleItem(t, p) : undefined;
      if (p === "cssFloat") return styleLive(t).get("float")?.value ?? "";
      if (p === "setProperty") {
        return (k, v, priority) => {
          v = String(v);
          priority = v === "" ? "" : String(priority ?? "");
          if (priority && !/^important$/i.test(priority)) return;
          stylePut(t, String(k).toLowerCase(), v, priority ? "important" : "");
        };
      }
      if (p === "removeProperty") {
        return (k) => {
          k = String(k).toLowerCase();
          const old = styleLive(t).get(k)?.value ?? "";
          n.setStyle(t.id, k, "");
          styleLive(t).delete(k);
          return old;
        };
      }
      if (p === "getPropertyValue") return (k) => styleLive(t).get(String(k).toLowerCase())?.value ?? "";
      return styleLive(t).get(kebab(p))?.value ?? "";
    },
    set(t, p, v) {
      if (p === "cssText") {
        // A whole declaration block is inline CSS, like the `style` attribute: the policy's
        // `style-src-attr` judges it, and a refused write leaves the block as it was. A single
        // property below is CSSOM, which no policy polices (a browser does not either).
        if (!n.styleAttrAllowed()) return true;
        const old = styleLive(t);
        for (const k of [...old.keys()]) n.setStyle(t.id, k, "");
        t.cur = new Map();
        for (const d of String(v).split(";")) {
          const i = d.indexOf(":");
          if (i <= 0) continue;
          const value = d.slice(i + 1).trim();
          const important = /!\s*important$/i.exec(value);
          stylePut(t, d.slice(0, i).trim().toLowerCase(),
            important ? value.slice(0, important.index).trimEnd() : value,
            important ? "important" : "");
        }
      } else if (p === "cssFloat") stylePut(t, "float", String(v));
      else stylePut(t, kebab(String(p)), String(v));
      return true;
    },
    has(t, p) {
      if (typeof p !== "string") return false;
      return styleProps.has(p) || styleMembers.has(p) ||
        (styleIndex.test(p) && Number(p) < styleLive(t).size);
    },
    // `for…in` and `Object.keys` see the declarations' indices and the property names, never the
    // proxy target's own `id` and `cur`.
    ownKeys(t) {
      const keys = [];
      for (let i = 0; i < styleLive(t).size; i += 1) keys.push(String(i));
      for (const name of styleProps) keys.push(name);
      return keys;
    },
    getOwnPropertyDescriptor(t, p) {
      if (typeof p !== "string" || !this.has(t, p) || styleMembers.has(p)) return undefined;
      return { value: this.get(t, p), writable: true, enumerable: true, configurable: true };
    },
  };
  // The input types whose value mode is "default": the `value` attribute is the value and the markup
  // default both, so the `_defaultValue` stash that keeps a text field's authored default aside does
  // not apply to them.
  const defaultValueMode = (id) =>
    n.tag(id) === "input" &&
    ["hidden", "submit", "image", "reset", "button", "checkbox", "radio", "file"].includes(
      (n.getAttr(id, "type") || "text").toLowerCase(),
    );
  // A text field is an `<input>` whose type carries text — not one of the default-value types — or a
  // `<textarea>`. The native refuses anything else anyway; this decides the quiet no-op.
  const isTextField = (id) =>
    (n.tag(id) === "input" && !defaultValueMode(id)) || n.tag(id) === "textarea";
  class Element extends Node {
    constructor(id, token) {
      super(id, token);
      // `style` is made on first use: a deep page can build thousands of elements without style.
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
        item(i) {
          const tokens = this._l();
          const at = Math.trunc(Number(i));
          return at >= 0 && at < tokens.length ? tokens[at] : null;
        },
        get value() { return n.getAttr(id, "class") || ""; },
        set value(v) {
          const text = String(v);
          if (text === "") n.delAttr(id, "class");
          else n.setAttr(id, "class", text);
        },
        // A token present at all is replaced in place; this list keeps no token validation, so an
        // empty or whitespace-bearing argument is accepted where a browser would throw. A token that is
        // not in the list is not an error: the answer is false, as every browser's is, so the guard
        // idiom a page writes (`if (!c.replace(a, b)) c.add(b)`) runs on.
        replace(oldToken, newToken) {
          const tokens = this._l();
          const at = tokens.indexOf(String(oldToken));
          if (at < 0) return false;
          tokens[at] = String(newToken);
          this._s(tokens);
          return true;
        },
        toString() { return n.getAttr(id, "class") || ""; },
      };
    }
    get style() {
      const state = { id: this._id, cur: null };
      const style = new Proxy(state, styleHandler);
      Object.defineProperty(this, "_styleState", { value: state, configurable: true });
      Object.defineProperty(this, "style", { value: style, configurable: true });
      return style;
    }
    get nodeType() { return 1; }
    get nodeName() { return this.tagName; }
    get tagName() { return n.tag(this._id).toUpperCase(); }
    get id() { return n.getAttr(this._id, "id") ?? ""; }
    set id(v) { n.setAttr(this._id, "id", String(v)); }
    get className() { return n.getAttr(this._id, "class") ?? ""; }
    set className(v) { n.setAttr(this._id, "class", String(v)); }
    // The HTML `hidden` attribute: a present attribute (whatever its value) hides the element.
    get hidden() { return n.getAttr(this._id, "hidden") != null; }
    set hidden(v) {
      if (v) n.setAttr(this._id, "hidden", "");
      else n.delAttr(this._id, "hidden");
    }
    get value() {
      if (n.tag(this._id) === "select") return this._chosen()[0]?.value ?? "";
      if (n.tag(this._id) === "option") return n.getAttr(this._id, "value") ?? this.textContent;
      return n.getValue(this._id) ?? "";
    }
    set value(v) {
      if (n.tag(this._id) !== "select") {
        // A script write changes the value the page shows, not the markup default `reset()` and
        // `defaultValue` restore, so the attribute it replaces is kept the first time. The types whose
        // value mode is "default" — hidden, submit, image, reset, button, checkbox, radio, file — have
        // no value state of their own: the write sets the attribute itself, so remembering it would
        // make a reset throw the write away.
        const defaultMode = defaultValueMode(this._id);
        if (defaultMode) {
          // The attribute is the only state of a default-mode input, so a stash saved while it was a
          // text field (or by `defaultValue`) must not outlive this write.
          this._defaultValue = undefined;
        } else if (this._defaultValue === undefined) {
          this._defaultValue = n.getAttr(this._id, "value") ?? "";
        }
        n.setValue(this._id, String(v));
        return;
      }
      // No option with that value leaves nothing marked, as in a browser.
      let hit = false;
      for (const o of this.querySelectorAll("option")) {
        const on = !hit && o.value === String(v);
        if (on) hit = true;
        o._mark(on);
      }
    }
    // A text field's own selection. Both refuse quietly on a control that is not one: a browser
    // throws only for the wrong control type, and there is nothing here to move.
    setSelectionRange(start, end) {
      if (isTextField(this._id)) n.selectRange(this._id, Number(start), Number(end));
    }
    select() {
      if (isTextField(this._id)) n.selectRange(this._id, 0, this.value.length);
    }
    hasAttribute(name) { return n.getAttr(this._id, String(name)) != null; }
    removeAttribute(name) {
      const key = String(name);
      n.delAttr(this._id, key);
      styleForget(this, key);
      // A removed value attribute is an empty markup default, not the last value a reset would restore.
      if (key.toLowerCase() === "value" && this._defaultValue !== undefined) this._defaultValue = "";
    }
    // A select's selected options by the rule the form data set uses (D70): blitz-dom keeps no option
    // selectedness, so the `selected` attribute is the state: every marked option of a `multiple`
    // select, the last marked one otherwise, and the first option when none is marked.
    _chosen() {
      const all = this.querySelectorAll("option");
      const marked = all.filter((o) => n.getAttr(o._id, "selected") != null);
      if (n.getAttr(this._id, "multiple") != null) return marked;
      return marked.length ? [marked[marked.length - 1]] : all.slice(0, 1);
    }
    _mark(on) {
      // The state this option had before anything changed it is its markup default; `form.reset()`
      // replays it. An option nothing touched still carries its `selected` attribute.
      if (this._defaultSelected === undefined) {
        this._defaultSelected = n.getAttr(this._id, "selected") != null;
      }
      if (on) n.setAttr(this._id, "selected", "");
      else n.delAttr(this._id, "selected");
    }
    get innerHTML() { return n.getHtml(this._id); }
    set innerHTML(v) { n.setHtml(this._id, String(v)); }
    // `outerHTML`: the element's own markup, attribute order as the serializer gives it, and a set that
    // takes this element's place with the parsed markup. The parse is the detached `innerHTML` setter's,
    // so a `<script>` in it never runs and the node and depth budgets hold as they do there; its
    // children move before this element, then it is removed. With no parent there is nothing to
    // replace, as in a browser.
    get outerHTML() { return n.getOuterHtml(this._id); }
    set outerHTML(v) {
      const p = this.parentNode;
      if (!p) return;
      const t = document.createDocumentFragment();
      t.innerHTML = String(v);
      p.insertBefore(t, this);
      p.removeChild(this);
    }
    get children() { return nodeList(this.childNodes.filter((k) => k.nodeType === 1)); }
    getAttribute(name) { return n.getAttr(this._id, String(name)) ?? null; }
    setAttribute(name, v) {
      const key = String(name);
      const text = String(v);
      n.setAttr(this._id, key, text);
      styleForget(this, key);
      // The value attribute is the markup default `reset()` restores: once a script has saved one, a
      // direct attribute write is the new default, as `defaultValue` reads the attribute in a browser.
      if (key.toLowerCase() === "value" && this._defaultValue !== undefined) this._defaultValue = text;
    }
    // `toggleAttribute` (alpha item 8): a boolean attribute as a switch; `force` pins the presence,
    // and a present attribute keeps its value under force=true rather than being rewritten.
    toggleAttribute(name, force) {
      const key = String(name), has = n.getAttr(this._id, key) != null;
      const on = force === undefined ? !has : !!force;
      if (on && !has) n.setAttr(this._id, key, "");
      else if (!on && has) n.delAttr(this._id, key);
      styleForget(this, key);
      return on;
    }
    appendChild(c) {
      if (c && c._fragment) { adoptFragment(this, c, null); return c; }
      n.append(this._id, idOf(c));
      return c;
    }
    insertBefore(c, ref) {
      if (c && c._fragment) { adoptFragment(this, c, ref); return c; }
      if (ref == null) { n.append(this._id, idOf(c)); return c; }
      n.insertBefore(this._id, idOf(c), idOf(ref));
      return c;
    }
    // `replaceChild`: a fragment's children take the old node's place in order; the old node is
    // returned, as in a browser. The move goes through the same budget-checked natives.
    replaceChild(c, old) {
      if (c === old) return old;
      if (c && c._fragment) {
        adoptFragment(this, c, old);
        n.remove(this._id, idOf(old));
        return old;
      }
      n.insertBefore(this._id, idOf(c), idOf(old));
      n.remove(this._id, idOf(old));
      return old;
    }
    removeChild(c) { n.remove(this._id, idOf(c)); return c; }
    // `attachShadow`: a component (docs.rs's rustdoc top bar, among others) attaches a root from its
    // `connectedCallback` and then fills it. This build lays out no shadow DOM — the root's children
    // are readable through the ordinary DOM calls, but nothing in it is drawn — so the call exists to
    // keep the rest of the component's script running; `shadowRoot` exposes the root in `open` mode
    // only, as a browser's does.
    attachShadow(init) {
      if (init === null || typeof init !== "object") {
        throw new TypeError("attachShadow: an init object with a mode is required");
      }
      const mode = init.mode;
      if (mode !== "open" && mode !== "closed") {
        throw new TypeError("attachShadow: mode must be 'open' or 'closed'");
      }
      if (this._shadow) {
        throw new DOMException(
          "attachShadow: the element already has a shadow root",
          "NotSupportedError",
        );
      }
      const id = n.create("div", false);
      const root = new DocumentFragment(id, NODE_TOKEN);
      cache.set(id, root);
      root.mode = mode;
      root.host = this;
      this._shadow = root;
      return root;
    }
    get shadowRoot() {
      return this._shadow && this._shadow.mode === "open" ? this._shadow : null;
    }
    querySelector(s) { return wrap(n.queryIn(this._id, String(s))); }
    querySelectorAll(s) { return nodeList(n.queryAllIn(this._id, String(s)).map(wrap)); }
    // A container's own collections, which older widgets call on an element and not only on the
    // document: the descendants the filter selects, in tree order and never the element itself,
    // rebuilt on every read as the document's are. `'*'` is every element; the class argument is
    // split like the document's own version, and an empty one matches nothing.
    getElementsByTagName(t) {
      return nodeList(n.descendants(this._id, "tag", String(t)).map(wrap));
    }
    getElementsByClassName(c) {
      return nodeList(n.descendants(this._id, "class", String(c)).map(wrap));
    }
    // ParentNode (D101).
    prepend(...items) {
      const ref = this.firstChild;
      for (const k of this._nodes(items)) this.insertBefore(k, ref);
    }
    append(...items) { for (const k of this._nodes(items)) this.appendChild(k); }
    // `replaceChildren` (alpha item 8): a re-render empties the parent, then appends the arguments in
    // order. A DocumentFragment argument contributes its children, not the container.
    replaceChildren(...items) {
      for (const k of this.childNodes) this.removeChild(k);
      for (const k of this._nodes(items)) this.appendChild(k);
    }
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
    // Geometry (CSSOM View) reads the box the last layout gave the element: zero before the first
    // frame (a page's first script run), outside the document and inside a `display: none` subtree.
    getBoundingClientRect() {
      const b = n.geometry(this._id);
      return b.length ? domRect(b[0], b[1], b[2], b[3]) : domRect(0, 0, 0, 0);
    }
    getClientRects() {
      const b = n.geometry(this._id);
      return b.length ? [domRect(b[0], b[1], b[2], b[3])] : [];
    }
    get offsetLeft() { return n.geometry(this._id)[4] ?? 0; }
    get offsetTop() { return n.geometry(this._id)[5] ?? 0; }
    get offsetWidth() { return n.geometry(this._id)[6] ?? 0; }
    get offsetHeight() { return n.geometry(this._id)[7] ?? 0; }
    // The root element's client size is the viewport's, which is how a page measures the window.
    get clientWidth() {
      return this === document.documentElement ? g.innerWidth : n.geometry(this._id)[8] ?? 0;
    }
    get clientHeight() {
      return this === document.documentElement ? g.innerHeight : n.geometry(this._id)[9] ?? 0;
    }
    get scrollWidth() { return n.geometry(this._id)[10] ?? 0; }
    get scrollHeight() { return n.geometry(this._id)[11] ?? 0; }
    get offsetParent() {
      const p = n.geometry(this._id)[12];
      return p === undefined || p < 0 ? null : wrap(p);
    }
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
    // `hasAttributes` is that same list non-empty: a page feature-tests it before reading
    // `attributes`, and a bare element answers false.
    hasAttributes() { return n.attrNames(this._id).length > 0; }
    // `el.attributes`: a named-node map of the element's attributes, built fresh on every read. It is
    // a snapshot — a `setAttribute` after the read is not in the map the page is holding, so a loop
    // that adds attributes cannot grow the list it is iterating. `item` past the end and
    // `getNamedItem` of a name that is not there are null, as on a browser's map.
    get attributes() {
      // One native walk gives every name and value in document order (an SVG `viewBox` keeps its case,
      // which `getAttr` would lowercase). The entries are own indexed properties as well as `item`,
      // because a page's common loop is `attributes[i]`; `item` answers only a real index, so
      // `item('length')` and `item('__proto__')` are null rather than the array's own members.
      const flat = n.attrPairs(this._id);
      const items = [];
      for (let i = 0; i + 1 < flat.length; i += 2) {
        items.push({
          name: flat[i],
          value: flat[i + 1],
          nodeName: flat[i],
          nodeValue: flat[i + 1],
        });
      }
      const map = {
        length: items.length,
        item: (i) => items[Number(i)] ?? null,
        getNamedItem(name) {
          const key = String(name);
          return items.find((it) => it.name === key) ?? null;
        },
        [Symbol.iterator]: () => items[Symbol.iterator](),
      };
      items.forEach((it, i) => { map[i] = it; });
      return map;
    }
    get dataset() { return datasetOf(this); }
    // `<canvas>` answers its 2D context (the canvas block at the end); every other element and kind
    // answers null, as a browser does for a context it cannot give.
    getContext(type) { return canvasContext(this, type); }
    // Scroll the viewport immediately using the existing layout. Inline alignment is ignored.
    scrollIntoView(arg) {
      const block = typeof arg === "object" && arg !== null
        ? String(arg.block ?? "start")
        : arg === false ? "end" : "start";
      n.scrollIntoView(this._id, block);
    }
    // An element's own scroll offset, from the last layout. The document element stands for the
    // viewport, as the page's scrolling element, so its offset is the window's.
    get scrollTop() {
      return this === document.documentElement ? g.scrollY : n.scrollPos(this._id)[1];
    }
    set scrollTop(v) {
      if (this === document.documentElement) g.scrollTo(0, v);
      else n.scrollElement(this._id, this.scrollLeft, Number(v));
    }
    get scrollLeft() { return this === document.documentElement ? 0 : n.scrollPos(this._id)[0]; }
    set scrollLeft(v) {
      if (this !== document.documentElement) n.scrollElement(this._id, Number(v), this.scrollTop);
    }
    // `scrollTo(x, y)` or `scrollTo({left, top})`; a member left out keeps its offset. `behavior`
    // is accepted and scrolls at once.
    scrollTo(x, y) {
      let left = this.scrollLeft, top = this.scrollTop;
      if (typeof x === "object" && x !== null) {
        if (x.left !== undefined) left = Number(x.left);
        if (x.top !== undefined) top = Number(x.top);
      } else {
        left = Number(x);
        top = Number(y);
      }
      if (this === document.documentElement) g.scrollTo(left, top);
      else n.scrollElement(this._id, left, top);
    }
    scroll(x, y) { this.scrollTo(x, y); }
    scrollBy(x, y) {
      const o = typeof x === "object" && x !== null ? x : { left: x, top: y };
      this.scrollTo({ left: this.scrollLeft + (Number(o.left) || 0), top: this.scrollTop + (Number(o.top) || 0) });
    }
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
    insertAdjacentElement(pos, el) {
      const p = String(pos).toLowerCase();
      if (p === "beforeend") this.appendChild(el);
      else if (p === "afterbegin") this.insertBefore(el, this.firstChild);
      else if (p === "beforebegin" && this.parentNode) this.parentNode.insertBefore(el, this);
      else if (p === "afterend" && this.parentNode) this.parentNode.insertBefore(el, this.nextSibling);
      else if (p === "beforebegin" || p === "afterend") return null;
      else throw new Error("insertAdjacentElement: bad position " + pos);
      return el;
    }
    insertAdjacentText(pos, text) {
      const t = document.createTextNode(String(text));
      const p = String(pos).toLowerCase();
      if (p === "beforeend") this.appendChild(t);
      else if (p === "afterbegin") this.insertBefore(t, this.firstChild);
      else if (p === "beforebegin" && this.parentNode) this.parentNode.insertBefore(t, this);
      else if (p === "afterend" && this.parentNode) this.parentNode.insertBefore(t, this.nextSibling);
      else if (p === "beforebegin" || p === "afterend") return;
      else throw new Error("insertAdjacentText: bad position " + pos);
    }
  }
  // The children of a DocumentFragment, in order, moved before `ref` in `parent` (appended when
  // `ref` is null): the fragment itself never enters the tree, and every move takes the same
  // budget-checked `append`/`insertBefore` native a normal insert does, so the depth and node rules
  // are not bypassed.
  const adoptFragment = (parent, frag, ref) => {
    for (const k of frag.childNodes.slice()) {
      if (ref == null) n.append(parent._id, idOf(k));
      else n.insertBefore(parent._id, idOf(k), idOf(ref));
      // The observer sees the child that arrived, not the fragment that carried it (which is empty
      // once the loop is done).
      moRecord("childList", parent._id, { addedNodes: [k] });
      // The fragment's children never pass the element `appendChild`/`insertBefore` wrappers, so the
      // custom element connected reaction is called here; a detached fragment connects nothing.
      if (ce.size && parent.isConnected) ceTree(k, "connectedCallback");
    }
  };
  // document.write/writeln (M7): stringify every argument and insert the markup where the parser would
  // put it — right after the running script element when there is one in the document, else at the end
  // of `body` (a shortcut: no implicit `document.open`, so a write appends). The markup takes the
  // detached `innerHTML` setter's path, so its 16 KiB cap, node/depth budgets and `RangeError` past
  // the cap are the ones there already. A `<script>` in it is rebuilt with `createElement` and
  // inserted, so it runs like a script the page appends and counts against MAX_ADDED_SCRIPTS.
  const writeMarkup = (text) => {
    const cur = document.currentScript;
    const inline = cur != null && cur.isConnected;
    const host = inline ? cur.parentNode : document.body;
    const ref = inline ? cur.nextSibling : null;
    const parsed = document.createDocumentFragment();
    parsed.innerHTML = text; // the setter's own cap: a bigger string throws its RangeError
    const moved = document.createDocumentFragment();
    for (const k of parsed.childNodes.slice()) {
      if (k.nodeType === 1 && n.tag(k._id) === "script") {
        parsed.removeChild(k);
        // One parsed by `innerHTML` never runs; one the page appends runs through the added-script
        // queue, so the write rebuilds it rather than moving it.
        const s = document.createElement("script");
        for (const name of n.attrNames(k._id)) {
          const v = n.getAttr(k._id, name);
          if (v != null) s.setAttribute(name, v);
        }
        s.textContent = k.textContent;
        // A written script is parser-inserted: CSP3's `'strict-dynamic'` trusts scripts the page
        // appended, not markup it wrote, so the engine marks it for the policy check.
        n.writtenScript(idOf(s));
        moved.appendChild(s);
      } else {
        moved.appendChild(k);
      }
    }
    adoptFragment(host, moved, ref);
  };
  // `NodeFilter`: the answers a walk's filter gives and the mask bits its `whatToShow` is made of.
  // Only the node kinds this DOM has are named, and `SHOW_ALL` is every bit, so a mask never has to
  // list them. There is no `NodeFilter` constructor in a browser either.
  const NodeFilter = {
    FILTER_ACCEPT: 1,
    FILTER_REJECT: 2,
    FILTER_SKIP: 3,
    SHOW_ELEMENT: 0x1,
    SHOW_TEXT: 0x4,
    SHOW_COMMENT: 0x80,
    SHOW_ALL: 0xffffffff,
  };
  // `document.createTreeWalker(root, whatToShow, filter)`: the subtree walk a sanitizer or template
  // helper runs over (the DOMPurify-style loop). The walk is a loop over `firstChild`/`nextSibling`/
  // `parentNode`, not recursion, so a deep tree costs heap rather than stack; it creates no node and
  // asks for no style. `FILTER_REJECT` hides a subtree, `FILTER_SKIP` descends into it and reports
  // nothing, and the root itself is never filtered — a browser's walk starts below it.
  class TreeWalker {
    constructor(root, whatToShow, filter, token) {
      if (token !== NODE_TOKEN) throw new TypeError("Illegal constructor");
      this.root = root;
      this.whatToShow = whatToShow;
      this.filter = filter;
      this.currentNode = root;
    }
    _answer(node) {
      if (!(this.whatToShow & (1 << (node.nodeType - 1)))) return NodeFilter.FILTER_SKIP;
      const f = this.filter;
      if (f == null) return NodeFilter.FILTER_ACCEPT;
      const r = typeof f === "function" ? f(node) : f.acceptNode(node);
      if (r === NodeFilter.FILTER_ACCEPT || r === NodeFilter.FILTER_REJECT) return r;
      return NodeFilter.FILTER_SKIP;
    }
    nextNode() {
      let node = this.currentNode;
      let answer = NodeFilter.FILTER_ACCEPT;
      for (;;) {
        while (answer !== NodeFilter.FILTER_REJECT && node.firstChild) {
          node = node.firstChild;
          answer = this._answer(node);
          if (answer === NodeFilter.FILTER_ACCEPT) {
            this.currentNode = node;
            return node;
          }
        }
        let sibling = null;
        while (node !== this.root) {
          sibling = node.nextSibling;
          if (sibling) break;
          node = node.parentNode;
          if (!node) return null;
        }
        if (!sibling) return null;
        node = sibling;
        answer = this._answer(node);
        if (answer === NodeFilter.FILTER_ACCEPT) {
          this.currentNode = node;
          return node;
        }
      }
    }
    previousNode() {
      let node = this.currentNode;
      while (node !== this.root) {
        let sibling = node.previousSibling;
        while (sibling) {
          node = sibling;
          let answer = this._answer(node);
          while (answer !== NodeFilter.FILTER_REJECT && node.lastChild) {
            node = node.lastChild;
            answer = this._answer(node);
          }
          if (answer === NodeFilter.FILTER_ACCEPT) {
            this.currentNode = node;
            return node;
          }
          sibling = node.previousSibling;
        }
        node = node.parentNode;
        if (!node || node === this.root) return null;
        if (this._answer(node) === NodeFilter.FILTER_ACCEPT) {
          this.currentNode = node;
          return node;
        }
      }
      return null;
    }
    parentNode() {
      let node = this.currentNode;
      while (node && node !== this.root) {
        node = node.parentNode;
        if (!node) return null;
        if (this._answer(node) === NodeFilter.FILTER_ACCEPT) {
          this.currentNode = node;
          return node;
        }
      }
      return null;
    }
  }
  // `document.createDocumentFragment()`: the detached container a page builds a list in before moving
  // it in. shortcut: only what list builders use is here — no `Range` and no clone on the fragment
  // itself, and the container is a detached element behind the scenes; the children move through the
  // normal budget-checked natives.
  class DocumentFragment extends Node {
    constructor(id, token) { super(id, token); this._fragment = true; }
    get nodeType() { return 11; }
    get nodeName() { return "#document-fragment"; }
    get parentNode() { return null; }
    get parentElement() { return null; }
    get children() { return nodeList(this.childNodes.filter((k) => k.nodeType === 1)); }
    _kids() { return nodeList(n.kids(this._id).map(wrap)); }
    appendChild(c) {
      if (c && c._fragment) { adoptFragment(this, c, null); return c; }
      n.append(this._id, idOf(c));
      return c;
    }
    insertBefore(c, ref) {
      if (c && c._fragment) { adoptFragment(this, c, ref); return c; }
      if (ref == null) { n.append(this._id, idOf(c)); return c; }
      n.insertBefore(this._id, idOf(c), idOf(ref));
      return c;
    }
    // A child still inside a fragment has the fragment as its parent here, and jQuery's `parseHTML`
    // leaves its nodes in one and then removes or replaces them; without these, `x.remove()`,
    // `c.replaceWith(d)` and the `parentNode.removeChild(x)` idiom throw. The fragment's own id is the
    // parent `n.remove` checks. A fragment's arrival goes through `adoptFragment`, as with an element.
    removeChild(c) { n.remove(this._id, idOf(c)); return c; }
    replaceChild(c, old) {
      if (c === old) return old;
      if (c && c._fragment) {
        adoptFragment(this, c, old);
        n.remove(this._id, idOf(old));
        return old;
      }
      n.insertBefore(this._id, idOf(c), idOf(old));
      n.remove(this._id, idOf(old));
      return old;
    }
    append(...items) { for (const k of this._nodes(items)) this.appendChild(k); }
    prepend(...items) {
      const ref = this.firstChild;
      for (const k of this._nodes(items)) this.insertBefore(k, ref);
    }
    querySelector(s) { return wrap(n.queryIn(this._id, String(s))); }
    querySelectorAll(s) { return nodeList(n.queryAllIn(this._id, String(s)).map(wrap)); }
    // The markup a page fills a fragment (or a shadow root) with: the same parse path and budgets as
    // an element's `innerHTML`, through the detached setter, so a `<script>` in it never runs.
    get innerHTML() { return n.getHtml(this._id); }
    set innerHTML(v) { n.setHtml(this._id, String(v)); }
  }
  // The class itself, so `x instanceof DocumentFragment` is a feature test a page can make.
  g.DocumentFragment = DocumentFragment;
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
  // The form interfaces' IDL attributes (alpha item 7's script side): the attribute, an HTML default,
  // and `undefined` on a tag the interface does not cover, where a browser has no such property. A
  // boolean setter adds or removes the attribute, a string setter sets it. A write on an uncovered tag
  // stays an ordinary own property, which is the state a custom element's `connectedCallback` keeps.
  const expando = (el, prop, v) =>
    Object.defineProperty(el, prop, { value: v, writable: true, enumerable: true, configurable: true });
  const textReflect = (prop, tags, attr, fallback, lower) => ({
    get() {
      if (!tags.includes(n.tag(this._id))) return undefined;
      const v = n.getAttr(this._id, attr) ?? fallback;
      return lower ? v.toLowerCase() : v;
    },
    set(v) {
      if (tags.includes(n.tag(this._id))) n.setAttr(this._id, attr, String(v));
      else expando(this, prop, v);
    },
  });
  const boolReflect = (prop, tags, attr) => ({
    get() { return tags.includes(n.tag(this._id)) ? n.getAttr(this._id, attr) != null : undefined; },
    set(v) {
      if (!tags.includes(n.tag(this._id))) { expando(this, prop, v); return; }
      if (v) n.setAttr(this._id, attr, ""); else n.delAttr(this._id, attr);
    },
  });
  // `form.action` is a URL: the attribute resolved against the document, as the IDL getter does; ""
  // when it is absent.
  const actionReflect = (prop, tags, attr) => ({
    get() {
      if (!tags.includes(n.tag(this._id))) return undefined;
      const v = n.getAttr(this._id, attr);
      if (v == null || v === "") return "";
      try { return new URL(v, n.getHref()).href; } catch (_) { return v; }
    },
    set(v) {
      if (tags.includes(n.tag(this._id))) n.setAttr(this._id, attr, String(v));
      else expando(this, prop, v);
    },
  });
  // An `<img>`'s `width`/`height` IDL members: the content attribute as a non-negative integer, 0
  // when it is absent or not a number. No intrinsic size is known here (images do not load in this
  // build), so the attribute is the whole value; a write on another tag stays an own property.
  const sizeReflect = (prop, attr) => ({
    get() {
      if (n.tag(this._id) !== "img") return undefined;
      return Math.max(0, Number.parseInt(n.getAttr(this._id, attr) ?? "", 10) || 0);
    },
    set(v) {
      if (n.tag(this._id) !== "img") { expando(this, prop, v); return; }
      const px = typeof v === "number" ? v : Number(v);
      n.setAttr(this._id, attr, String(Math.max(0, Number.isFinite(px) ? Math.trunc(px) : 0)));
    },
  });
  // A control an ancestor `<fieldset disabled>` disables: the element itself is focusable, but the
  // fieldset's markup disables everything inside it except the controls inside its first `<legend>`
  // child (the HTML spec's exemption). Fieldsets nest, so every disabled ancestor is asked.
  const disabledByFieldset = (el) => {
    for (let p = el.parentElement; p; p = p.parentElement) {
      if (p.tagName !== "FIELDSET" || !p.disabled) continue;
      const legend = p.children.find((child) => child.tagName === "LEGEND");
      if (!legend || !legend.contains(el)) return true;
    }
    return false;
  };
  class HTMLElement extends Element {
    // A page's `super()` from a custom element's constructor has no node id or token to give: the
    // object under construction is the thin shell whose prototype is the element being upgraded
    // (`constructElement`), and the element already owns its node state. Any other tokenless call is
    // a page's `new HTMLElement()`, which stays illegal.
    constructor(id, token) {
      if (token !== NODE_TOKEN) {
        if (constructing === null) throw new TypeError("Illegal constructor");
        // `new.target` is the shell's `new.target`, whose prototype is the element and whose slot in
        // `constructing` is what makes this branch reachable at all.
        return Object.create(new.target.prototype);
      }
      super(id, token);
    }
    // Form state: a change by script fires no input or change event, as in a browser.
    get checked() { return n.tag(this._id) === "input" ? !!n.getChecked(this._id) : undefined; }
    set checked(v) {
      if (n.tag(this._id) !== "input") return;
      const on = !!v;
      n.setChecked(this._id, on);
      const name = n.getAttr(this._id, "name");
      if (on && name && (n.getAttr(this._id, "type") ?? "").toLowerCase() === "radio") {
        const root = this.closest("form") ?? document;
        for (const p of root.querySelectorAll("input")) {
          if (p._id !== this._id && p.getAttribute("name") === name && (p.getAttribute("type") ?? "").toLowerCase() === "radio") {
            n.setChecked(p._id, false);
          }
        }
      }
    }
    get defaultChecked() { return n.getAttr(this._id, "checked") != null; }
    set defaultChecked(v) { if (v) n.setAttr(this._id, "checked", ""); else n.delAttr(this._id, "checked"); }
    // The markup default `form.reset()` restores: the `value` attribute, or a textarea's original
    // text, which its editor keeps apart from the typed value.
    get defaultValue() {
      if (n.tag(this._id) === "textarea") return this.textContent;
      if (n.tag(this._id) !== "input") return undefined;
      // A default-mode input's attribute is both its value and its default, so a stash saved while it
      // was a text field must not be restored into it.
      if (defaultValueMode(this._id)) return n.getAttr(this._id, "value") ?? "";
      return this._defaultValue ?? (n.getAttr(this._id, "value") ?? "");
    }
    set defaultValue(v) {
      if (n.tag(this._id) === "textarea") this.textContent = String(v);
      else if (n.tag(this._id) === "input") {
        const text = String(v);
        n.setAttr(this._id, "value", text);
        // In default mode the attribute is the only state: drop any stash saved in text mode so a
        // later switch back to `type=text` reads the attribute, not the old default.
        this._defaultValue = defaultValueMode(this._id) ? undefined : text;
      }
    }
    get disabled() { return n.getAttr(this._id, "disabled") != null; }
    set disabled(v) { if (v) n.setAttr(this._id, "disabled", ""); else n.delAttr(this._id, "disabled"); }
    // A page that focuses its own control from script (`autofocus` on load, a focus manager, a click
    // handler). A browser refuses a control the markup disables — the attribute is present, whatever
    // its value, or an ancestor `<fieldset disabled>` holds it — and a node that is not in the
    // document, which blitz's `set_focus_to` refuses itself; either way the focus stays where it was.
    // The move queues the `focus`/`focusin` (and `blur`/`focusout`) events the Tab path fires; the
    // shell delivers them on the event loop.
    focus() {
      if (this.disabled || disabledByFieldset(this)) return;
      n.focusElement(this._id);
    }
    // `blur()`: the focus goes back to the body, as a browser leaves it; the engine drops
    // `:focus-within` and queues the same `blur`/`focusout` events a move to another element does.
    blur() {
      if (document.activeElement === this) n.clearFocus();
    }
    // A page that activates its own control from script. The engine holds the document while this
    // script runs, so the click is the shell's to play: it sends the pointer pair a user's click
    // sends, so listeners run (target, bubbling, cancelable), `preventDefault` stops the activation,
    // and a link or submit travels the navigation queue. A disabled control is not activated and
    // fires nothing; a file input needs the user's own gesture for its dialog.
    click() {
      if (this.disabled) return;
      if (n.tag(this._id) === "input" && String(n.getAttr(this._id, "type") || "").toLowerCase() === "file") return;
      n.click(this._id);
    }
    // A page that submits its own form from script (`form.submit()`). Like `click()`, the engine holds
    // the document while this script runs, so the submit is the shell's to queue; it sends the data set
    // a submit control sends, without a submitter and without firing the `submit` event.
    submit() { n.formSubmit(this._id); }
    // `requestSubmit` runs a submit control's own rules: the `submit` event first (a prevented one
    // sends nothing), then the same queued navigation a click would make. A submitter must be one of
    // this form's enabled submit buttons; with none named, the first such button is the submitter, and
    // a form with no button still submits without one.
    requestSubmit(submitter) {
      const isSubmit = (el) => {
        if (!(el instanceof Element)) return false;
        const tag = el.tagName;
        const type = String(el.getAttribute("type") || (tag === "BUTTON" ? "submit" : "")).toLowerCase();
        if (tag === "BUTTON") return type === "submit";
        return tag === "INPUT" && (type === "submit" || type === "image");
      };
      const owned = (el) => el.closest("form") === this && !el.hasAttribute("disabled");
      let chosen = null;
      if (submitter != null) {
        if (!isSubmit(submitter) || !owned(submitter)) {
          throw new TypeError("requestSubmit: the submitter is not a submit button of this form");
        }
        chosen = submitter;
      } else {
        chosen = this.querySelectorAll("button,input").find((el) => isSubmit(el) && owned(el)) ?? null;
      }
      const ev = new Ev("submit", { bubbles: true, cancelable: true, target: this, submitter: chosen });
      this.dispatchEvent(ev);
      if (ev.defaultPrevented) return;
      n.formRequestSubmit(this._id, chosen ? chosen._id : -1);
    }
    // `form.reset()`: one bubbling cancelable `reset` at the form, then every control the form owns
    // goes back to its markup default. A prevented reset changes nothing.
    reset() {
      if (n.tag(this._id) !== "form") return;
      // A listener cannot re-enter the reset it is already inside: the spec's "locked for reset"
      // flag, which keeps a `reset` handler that calls `form.reset()` from recursing.
      if (this._resetting) return;
      this._resetting = true;
      try {
        if (!this.dispatchEvent(new Ev("reset", { bubbles: true, cancelable: true }))) return;
        for (const c of this.elements) {
          const tag = n.tag(c._id);
          if (tag === "input") {
            const type = (n.getAttr(c._id, "type") || "text").toLowerCase();
            if (type === "checkbox" || type === "radio") {
              n.setChecked(c._id, n.getAttr(c._id, "checked") != null);
            } else if (type !== "file") {
              // A file input's value is the user's choice; script cannot set or clear it here.
              n.setValue(c._id, c.defaultValue);
            }
          } else if (tag === "textarea") {
            n.setValue(c._id, c.defaultValue);
          } else if (tag === "select") {
            for (const o of c.querySelectorAll("option")) {
              o._mark(o._defaultSelected ?? (n.getAttr(o._id, "selected") != null));
            }
          }
        }
      } finally {
        this._resetting = false;
      }
    }
    get options() { return n.tag(this._id) === "select" ? this.querySelectorAll("option") : undefined; }
    // A form's controls in tree order, rebuilt on each read (D220): the listed elements a form data
    // set knows, so a library can read or disable them without walking the tree. Only the form's own
    // subtree — a control associated by `form=` elsewhere is not in this list.
    get elements() {
      if (n.tag(this._id) !== "form") return undefined;
      return collection(
        this.querySelectorAll("input,select,textarea,button,fieldset,output,object"),
      );
    }
    get selectedOptions() { return n.tag(this._id) === "select" ? this._chosen() : undefined; }
    get selectedIndex() {
      if (n.tag(this._id) !== "select") return undefined;
      const first = this._chosen()[0];
      return first ? this.querySelectorAll("option").findIndex((o) => o._id === first._id) : -1;
    }
    set selectedIndex(i) {
      if (n.tag(this._id) !== "select") return;
      this.querySelectorAll("option").forEach((o, k) => o._mark(k === Number(i)));
    }
    get selected() {
      if (n.tag(this._id) !== "option") return undefined;
      const select = this.closest("select");
      return select ? select._chosen().some((o) => o._id === this._id) : n.getAttr(this._id, "selected") != null;
    }
    set selected(v) {
      if (n.tag(this._id) !== "option") return;
      const select = this.closest("select");
      if (v && select && n.getAttr(select._id, "multiple") == null) {
        for (const o of select.querySelectorAll("option")) o._mark(o._id === this._id);
      } else {
        this._mark(!!v);
      }
    }
    get text() { return n.tag(this._id) === "option" ? this.textContent : undefined; }
    get index() {
      const select = n.tag(this._id) === "option" ? this.closest("select") : null;
      return select ? select.querySelectorAll("option").findIndex((o) => o._id === this._id) : undefined;
    }
    get href() { return urlAttr(this, "href", ["a", "area", "link", "base"]); }
    set href(v) { n.setAttr(this._id, "href", String(v)); }
    get src() { return urlAttr(this, "src", ["img", "iframe", "source", "audio", "video", "embed", "track", "input"]); }
    set src(v) { n.setAttr(this._id, "src", String(v)); }
  }
  Object.defineProperties(HTMLElement.prototype, {
    type: textReflect("type", ["input"], "type", "text", true),
    name: textReflect("name", ["input"], "name", ""),
    placeholder: textReflect("placeholder", ["input"], "placeholder", ""),
    required: boolReflect("required", ["input"], "required"),
    multiple: boolReflect("multiple", ["input"], "multiple"),
    min: textReflect("min", ["input"], "min", ""),
    max: textReflect("max", ["input"], "max", ""),
    step: textReflect("step", ["input"], "step", ""),
    pattern: textReflect("pattern", ["input"], "pattern", ""),
    action: actionReflect("action", ["form"], "action"),
    method: textReflect("method", ["form"], "method", "get", true),
    enctype: textReflect("enctype", ["form"], "enctype", "application/x-www-form-urlencoded"),
    target: textReflect("target", ["form"], "target", ""),
    noValidate: boolReflect("noValidate", ["form"], "novalidate"),
    width: sizeReflect("width", "width"),
    height: sizeReflect("height", "height"),
  });
  class HTMLLinkElement extends HTMLElement {}
  class HTMLScriptElement extends HTMLElement {
    // `document.currentScript.src` is how a loader finds its own URL; an inline script reports the
    // document's URL (F011 failure 5).
    get src() {
      const s = n.getAttr(this._id, "src");
      return s == null || s === "" ? n.getHref() : n.resolve(s);
    }
    set src(v) { n.setAttr(this._id, "src", String(v)); }
    // A loader picks a script's kind and timing through these before it inserts the element
    // (`s.type = "module"`), so each reflects its attribute.
    get type() { return n.getAttr(this._id, "type") ?? ""; }
    set type(v) { n.setAttr(this._id, "type", String(v)); }
    get noModule() { return n.getAttr(this._id, "nomodule") != null; }
    set noModule(v) { if (v) n.setAttr(this._id, "nomodule", ""); else n.delAttr(this._id, "nomodule"); }
    get defer() { return n.getAttr(this._id, "defer") != null; }
    set defer(v) { if (v) n.setAttr(this._id, "defer", ""); else n.delAttr(this._id, "defer"); }
    get async() { return n.getAttr(this._id, "async") != null; }
    set async(v) { if (v) n.setAttr(this._id, "async", ""); else n.delAttr(this._id, "async"); }
  }
  // An element is wrapped in its tag's own interface where it has one here, so `instanceof
  // HTMLInputElement` and `HTMLAnchorElement.prototype` work (GitHub issue 8: a polyfill bundle reads
  // `.prototype` of interfaces this tree never had). Each is an empty subclass — every member still
  // lives on `HTMLElement` — so the chain is all that changes. `div` and the tags not listed stay plain
  // `HTMLElement`s (a test pins a `div`'s prototype), and the tag alone decides, so an SVG `<a>` is an
  // `HTMLAnchorElement` too (KNOWN_ISSUES). The constructors stay illegal: `HTMLElement`'s tokenless
  // branch throws outside a custom element's upgrade.
  class HTMLMediaElement extends HTMLElement {}
  const tagInterface = (name, tags, base = HTMLElement) => {
    const C = { [name]: class extends base {} }[name];
    for (const t of tags) TAG_INTERFACES.set(t, C);
    g[name] = C;
  };
  g.HTMLMediaElement = HTMLMediaElement;
  // bounded: constant
  for (const [name, tags] of [
    ["HTMLAnchorElement", ["a"]], ["HTMLAreaElement", ["area"]], ["HTMLBRElement", ["br"]],
    ["HTMLBodyElement", ["body"]], ["HTMLButtonElement", ["button"]], ["HTMLCanvasElement", ["canvas"]],
    ["HTMLDialogElement", ["dialog"]], ["HTMLEmbedElement", ["embed"]], ["HTMLFieldSetElement", ["fieldset"]],
    ["HTMLFormElement", ["form"]], ["HTMLHRElement", ["hr"]], ["HTMLHeadElement", ["head"]],
    ["HTMLHeadingElement", ["h1", "h2", "h3", "h4", "h5", "h6"]], ["HTMLHtmlElement", ["html"]],
    ["HTMLIFrameElement", ["iframe"]], ["HTMLImageElement", ["img"]], ["HTMLInputElement", ["input"]],
    ["HTMLLIElement", ["li"]], ["HTMLLabelElement", ["label"]], ["HTMLLegendElement", ["legend"]],
    ["HTMLMetaElement", ["meta"]], ["HTMLOListElement", ["ol"]], ["HTMLObjectElement", ["object"]],
    ["HTMLOptGroupElement", ["optgroup"]], ["HTMLOptionElement", ["option"]],
    ["HTMLParagraphElement", ["p"]], ["HTMLPictureElement", ["picture"]], ["HTMLPreElement", ["pre"]],
    ["HTMLProgressElement", ["progress"]], ["HTMLSelectElement", ["select"]],
    ["HTMLSlotElement", ["slot"]], ["HTMLSourceElement", ["source"]], ["HTMLSpanElement", ["span"]],
    ["HTMLStyleElement", ["style"]], ["HTMLTableCellElement", ["td", "th"]],
    ["HTMLTableElement", ["table"]], ["HTMLTableRowElement", ["tr"]],
    ["HTMLTableSectionElement", ["thead", "tbody", "tfoot"]], ["HTMLTemplateElement", ["template"]],
    ["HTMLTextAreaElement", ["textarea"]], ["HTMLTitleElement", ["title"]], ["HTMLUListElement", ["ul"]],
  ]) tagInterface(name, tags);
  tagInterface("HTMLAudioElement", ["audio"], HTMLMediaElement);
  tagInterface("HTMLVideoElement", ["video"], HTMLMediaElement);
  // `Document`, `HTMLDocument` and `Window` exist for `instanceof` and `.prototype` reads, and build
  // nothing. The document here is a plain object, not a `Node` wrapper, so `Document.prototype` sits
  // on `EventTarget` rather than `Node`, and the document's members are its own: a page that patches
  // `Document.prototype.x` does not reach `document.x` (KNOWN_ISSUES). The global's prototype becomes
  // `Window.prototype` where the document is made.
  class Document extends EventTarget {
    constructor() { throw new TypeError("Illegal constructor"); }
  }
  class HTMLDocument extends Document {}
  class Window extends EventTarget {
    constructor() { throw new TypeError("Illegal constructor"); }
  }
  // The interface constructors a site feature-detects — `Element` is the first line mozilla.org's
  // bundle touches — are the very classes every wrapper's prototype chain is built on, so the globals
  // add no capability and change no behaviour.
  g.EventTarget = EventTarget;
  g.Node = Node;
  g.CharacterData = CharacterData;
  g.Element = Element;
  g.Text = Text;
  g.Comment = Comment;
  g.Document = Document;
  g.HTMLDocument = HTMLDocument;
  g.Window = Window;
  g.HTMLElement = HTMLElement;
  g.HTMLLinkElement = HTMLLinkElement;
  g.HTMLScriptElement = HTMLScriptElement;
  // A live-ish list: built from a fresh query on every read, so a form the page adds shows up on the
  // next read, with the members the HTMLCollection surface offers — numeric index, `length`,
  // `namedItem` (a `name` or `id` match), and an iterator (D220).
  const collection = (items) => {
    const list = { length: items.length };
    for (let i = 0; i < items.length; i += 1) list[i] = items[i];
    list.namedItem = (name) => {
      const key = String(name);
      return items.find(
        (item) => n.getAttr(item._id, "name") === key || n.getAttr(item._id, "id") === key,
      ) ?? null;
    };
    list[Symbol.iterator] = () => items[Symbol.iterator]();
    return list;
  };
  // A list a page reads by index, iterates or calls `item(i)` on, as a browser's NodeList: the array
  // these reads already build, plus `item` — the node at `i`, or null past either end.
  const nodeList = (items) => {
    items.item = (i) => {
      const k = Math.trunc(Number(i));
      return k >= 0 && k < items.length ? items[k] : null;
    };
    return items;
  };
  const document = watch({
    nodeType: 9,
    // The document is not a document node here, so there is no parent document to point at; the
    // spec answers null all the same, and code that spots a Document by `ownerDocument === null`
    // needs that. A node's `ownerDocument` is the document (see `Node`).
    ownerDocument: null,
    _l: {},
    // The document is a plain object here, not a `Node` wrapper, so this is the one identity
    // comparison a page can call on it: true only for the document itself.
    isSameNode(other) { return other === document; },
    getElementById: (id) => wrap(n.byId(String(id))),
    querySelector: (s) => wrap(n.query(String(s))),
    querySelectorAll: (s) => nodeList(n.queryAll(String(s)).map(wrap)),
    createElement: (t) => wrap(n.create(String(t), true)),
    createElementNS: (ns, t) => wrap(n.createNS(String(ns), String(t), true)),
    createComment: (s) => wrap(n.createComment(String(s))),
    // The walk itself is `TreeWalker`'s; `whatToShow` defaults to every bit, as a browser's does, and
    // a filter is a function or an object with `acceptNode`.
    createTreeWalker(root, whatToShow, filter) {
      if (!(root instanceof Node)) throw new TypeError("createTreeWalker: the root is not a Node");
      if (filter != null && typeof filter !== "function" && typeof filter.acceptNode !== "function") {
        throw new TypeError("createTreeWalker: the filter has no acceptNode");
      }
      return new TreeWalker(
        root,
        whatToShow == null ? NodeFilter.SHOW_ALL : whatToShow >>> 0,
        filter ?? null,
        NODE_TOKEN,
      );
    },
    createTextNode: (s) => wrap(n.createText(String(s))),
    // `document.importNode`: the turbo/htmx pattern — markup parsed elsewhere (a `DOMParser` fragment)
    // brought into this document. The copy is `Node.cloneNode`'s, so it is made by the same
    // `create`/`append` natives a script builds a tree with and is charged the same node and depth
    // budgets; it is detached, belongs to this document, and the original is untouched. `deep`
    // defaults to false, as in a browser, so children are copied only when asked. The document itself
    // is not a `Node` wrapper here (it is a plain object) — and a browser cannot import a document
    // either — so it, like every other non-node, is refused rather than given an invented parent.
    importNode(node, deep) {
      if (!(node instanceof Node)) throw new TypeError("importNode: the argument is not a Node");
      return node.cloneNode(!!deep);
    },
    createDocumentFragment: () => {
      // The backing element gets no wrapper of its own: the fragment is what its children's
      // `parentNode` reads, so the container cannot be reached and inserted as an ordinary element.
      const id = n.create("div", false);
      const fragment = new DocumentFragment(id, NODE_TOKEN);
      cache.set(id, fragment);
      return fragment;
    },
    // The window this document is shown in: the global object, which is what `window` is here.
    get defaultView() { return g; },
    get body() { return wrap(n.query("body")); },
    get head() { return wrap(n.query("head")); },
    get documentElement() { return wrap(n.query("html")); },
    // `document.activeElement`: the element that holds the focus, and the body while nothing is focused
    // — blitz answers its root element (`<html>`) when no node has been focused, which is not what a
    // page reads.
    get activeElement() {
      const el = wrap(n.activeElement());
      return el && el !== this.documentElement ? el : this.body;
    },
    get title() { return n.getTitle(); },
    // The encoding the response declared (uppercased, `UTF-8` when it named none) and the MIME type
    // the shell decided: a page reads them to pick a parser or a charset. The shell hands both in
    // when the document is built; a script never chooses them.
    get characterSet() { return n.characterSet(); },
    get contentType() { return n.contentType(); },
    // `document.lastModified`: the response's `Last-Modified` header, verbatim, so a page that prints
    // "last updated" reads the server's own words. When the response named none — and when the
    // document stands behind no response at all — the standard's answer is the time the document was
    // made, spelled the way a response header is. One string read, so it cannot throw.
    get lastModified() { return n.lastModified() || new Date().toUTCString(); },
    set title(v) { n.setTitle(String(v)); },
    // F011 failure 5 (D80): what the survey's pages asked the document for.
    get scripts() { return document.querySelectorAll("script"); },
    // The document's forms in tree order, rebuilt on each read (D220); `namedItem` answers to a
    // form's `name` or `id`, and a name that matches nothing is null rather than a throw.
    get forms() { return collection(document.querySelectorAll("form")); },
    get currentScript() { const id = n.currentScript(); return id == null ? null : wrap(id); },
    write: (...args) => writeMarkup(args.map((a) => String(a)).join("")),
    writeln: (...args) => writeMarkup(args.map((a) => String(a)).join("") + "\n"),
    // `document.readyState`: the engine's stage — "loading" while its scripts run, "interactive"
    // between DOMContentLoaded and load, "complete" after — so a page that waits for the lifecycle or
    // branches on "loading" takes the browser's path. An engine with no page lifecycle answers
    // "complete", as this getter always used to.
    get readyState() { return n.readyState(); },
    // The tab's visibility: hidden while the tab is in the background, and from the moment the page
    // starts to unload.
    get hidden() { return leaving || !pageVisible; },
    get visibilityState() { return leaving || !pageVisible ? "hidden" : "visible"; },
    // KNOWN_ISSUES' location entry assumed `document.URL`: the loaded address, which a URL a
    // `pushState` left behind does not change (`location.href` is that one). `documentURI` is the
    // same string; `baseURI` is the document's `<base href>` once the shell installed a same-origin
    // one, and the loaded address otherwise. `compatMode` is the standards mode: Blitz exposes no
    // quirks mode, so a layout branch takes that path every time.
    get URL() { return n.getHref(); },
    get documentURI() { return n.getHref(); },
    get baseURI() { return n.getBaseHref(); },
    get compatMode() { return "CSS1Compat"; },
    // This build scrolls the document element, so that is the page's scrolling element.
    get scrollingElement() { return document.documentElement; },
    // The topmost element at a viewport point, and every element there topmost first, from the
    // last layout: null and empty before the first frame and outside the viewport.
    elementFromPoint(x, y) { return wrap(n.pointHit(Number(x), Number(y), false)[0] ?? null); },
    elementsFromPoint(x, y) { return n.pointHit(Number(x), Number(y), true).map(wrap); },
    // The real jar, through the provider the shell installs: the document's own cookies less the
    // `HttpOnly` ones, and a write filed as a `Set-Cookie` from this address would be. An opaque
    // document, or one with no jar handed to it, reads "" and writes nowhere.
    get cookie() { return n.cookieGet(); },
    set cookie(v) { n.cookieSet(String(v)); },
    // The page whose link led here; empty for a typed address, a bookmark, a history move or a
    // restored tab. The shell hands it in at build time — a script never chooses it.
    get referrer() { return n.referrer(); },
    get all() { return undefined; },
    get fonts() { return { ready: Promise.resolve() }; },
    getElementsByTagName(t) { return document.querySelectorAll(String(t)); },
    getElementsByClassName(c) {
      const sel = String(c).trim().split(/\s+/).filter(Boolean).map((x) => "." + x).join("");
      return sel ? document.querySelectorAll(sel) : nodeList([]);
    },
    // The elements whose `name` attribute is exactly this, in document order — a form's named
    // controls are how a page reads its CSRF, line item and radio fields. Rebuilt on every read, so
    // a node the page removes leaves the next answer.
    getElementsByName(name) {
      const key = String(name);
      // A node list like the query collections: `filter` builds a fresh array, so the list's
      // `item(i)` is put back on it.
      return nodeList(
        document.querySelectorAll("[name]").filter((el) => n.getAttr(el._id, "name") === key),
      );
    },
    // The document's link collections in tree order, rebuilt on every read as `scripts` is: a link or
    // area with an `href`, an `a` with a `name` (the pre-HTML5 anchor), and every `img`.
    get links() { return document.querySelectorAll("a[href],area[href]"); },
    get anchors() { return document.querySelectorAll("a[name]"); },
    // The document's `img` elements in tree order: an array-backed snapshot built on each read (a
    // later append shows on the next read, not this one). `naturalWidth`, `complete`, `decode()` and
    // the loading events are out of scope here — this build does not load images for a page.
    get images() { return document.querySelectorAll("img"); },
    // A single-window shell is the focused window; a headless run has nothing else to focus.
    hasFocus() { return true; },
    // The interface the argument names, from the DOM's legacy table (any letter case), built
    // uninitialized for an `init*Event` call. A name outside the table throws, as in a browser: a
    // script probing `createEvent("TouchEvent")` for touch support reads the throw as "no".
    createEvent(name) {
      const C = eventInterface(String(name).toLowerCase());
      if (!C) {
        throw new DOMException(`The provided event type ("${name}") is invalid`, "NotSupportedError");
      }
      const ev = new C("");
      ev.cancelable = false;
      return ev;
    },
    // A second document is out of scope: the member exists so a page's `cloneNode` call answers
    // null instead of throwing (KNOWN_ISSUES).
    cloneNode() { return null; },
    get location() { return g.location; },
    set location(v) { g.location = v; },
  }, "Document");
  Object.assign(document, ET);
  Object.setPrototypeOf(document, HTMLDocument.prototype);
  Object.setPrototypeOf(g, Window.prototype);
  const fmt = (a) => a.map((x) => { try { return String(x); } catch (_) { return "?"; } }).join(" ");
  g.document = document;
  g.window = g;
  // The preloader constructor older pages open with (`var i = new Image(); i.src = "/next.png"`):
  // an `<img>` made through the document's own `createElement`, detached until the page inserts it.
  // The optional arguments are the `width`/`height` attributes; loading stays out of scope.
  g.Image = function Image(w, h) {
    const img = document.createElement("img");
    if (w !== undefined) img.width = w;
    if (h !== undefined) img.height = h;
    return img;
  };
  // The legacy `OnErrorEventHandler` (HTML): set, called with five arguments; returning true handles
  // the throw. `null` is what a browser reads before a page sets one.
  g.onerror = null;
  // F011 failure 4 (D77): a bundle feature-detects `self` on its first line; it is the global object.
  g.self = g;
  // This build has no frames: every window is a top-level one, so its parent and top are itself, it
  // sits in no frame element, holds no child frames, and nothing opened it. Each is [Replaceable], as
  // `innerWidth` is: a script that assigns one (`window.opener = null` is common) replaces it
  // instead of throwing.
  const replaceable = (name, value) => ({
    get: () => value(),
    set: (v) => expando(g, name, v),
    enumerable: true,
    configurable: true,
  });
  Object.defineProperties(g, {
    parent: replaceable("parent", () => g),
    top: replaceable("top", () => g),
    opener: replaceable("opener", () => null),
    frameElement: replaceable("frameElement", () => null),
    closed: replaceable("closed", () => false),
    length: replaceable("length", () => 0),
  });
  // A responsive script measures its viewport: `innerWidth`/`innerHeight` in CSS pixels, and
  // `devicePixelRatio` the scale they were divided by. Each read asks the document's own viewport, so a
  // resize is seen and nothing is cached. Each is [Replaceable]: a strict-mode write replaces the
  // accessor with a data property instead of throwing and ending the script.
  const viewport = () => n.viewport();
  Object.defineProperties(g, {
    innerWidth: {
      get: () => viewport().width,
      set: (v) => expando(g, "innerWidth", v),
      enumerable: true,
      configurable: true,
    },
    innerHeight: {
      get: () => viewport().height,
      set: (v) => expando(g, "innerHeight", v),
      enumerable: true,
      configurable: true,
    },
    devicePixelRatio: {
      get: () => viewport().dpr,
      set: (v) => expando(g, "devicePixelRatio", v),
      enumerable: true,
      configurable: true,
    },
  });
  // `window.name` is the tab's, not the document's: the shell hands every document built in a tab the
  // same cell, so a name a page writes survives navigation and reload within its site, and a
  // navigation to another site starts it over (the engine decides, where each document is born). The
  // native caps it (truncating rather than refusing) and charges no page budget for the write.
  Object.defineProperty(g, "name", {
    get: () => n.windowName(),
    set: (v) => { n.setWindowName(String(v)); },
    enumerable: true,
    configurable: true,
  });
  // Console: every level goes through the one `meow-js console:` line the engine builds, so the
  // escaping and length rules are the same for each. The timing and counting members keep their state
  // in this closure and report as that same line; a missing label means "default", and the clock is
  // performance.now(), so a page measures its own time.
  const console = {
    log: (...a) => n.log("log", fmt(a)),
    info: (...a) => n.log("log", fmt(a)),
    warn: (...a) => n.log("warn", fmt(a)),
    error: (...a) => n.log("error", fmt(a)),
  };
  const consoleLabel = (label) => (label === undefined ? "default" : String(label));
  // A page can name labels without end, so each table keeps the newest thousand and drops the oldest;
  // a dropped label behaves like one that was never timed.
  const MAX_CONSOLE_LABELS = 1000;
  const remember = (map, key, value) => {
    if (!map.has(key) && map.size >= MAX_CONSOLE_LABELS) map.delete(map.keys().next().value);
    map.set(key, value);
  };
  // bounded: MAX_CONSOLE_LABELS (1000) — remember() deletes the oldest label past the cap.
  const consoleTimers = new Map();
  // bounded: MAX_CONSOLE_LABELS (1000) — remember() deletes the oldest label past the cap.
  const consoleCounts = new Map();
  Object.defineProperties(console, {
    time: {
      value: (label) => { remember(consoleTimers, consoleLabel(label), n.now()); },
      writable: true,
      configurable: true,
    },
    timeLog: {
      value: (label) => {
        const key = consoleLabel(label);
        if (!consoleTimers.has(key)) { console.warn("timer '" + key + "' does not exist"); return; }
        console.log(key + ": " + (n.now() - consoleTimers.get(key)) + " ms");
      },
      writable: true,
      configurable: true,
    },
    timeEnd: {
      value: (label) => {
        const key = consoleLabel(label);
        if (!consoleTimers.has(key)) { console.warn("timer '" + key + "' does not exist"); return; }
        const ms = n.now() - consoleTimers.get(key);
        consoleTimers.delete(key);
        console.log(key + ": " + ms + " ms");
      },
      writable: true,
      configurable: true,
    },
    count: {
      value: (label) => {
        const key = consoleLabel(label);
        const next = (consoleCounts.get(key) || 0) + 1;
        remember(consoleCounts, key, next);
        console.log(key + ": " + next);
      },
      writable: true,
      configurable: true,
    },
    countReset: {
      value: (label) => { consoleCounts.delete(consoleLabel(label)); },
      writable: true,
      configurable: true,
    },
    assert: {
      value: (ok, ...a) => {
        if (ok) return;
        console.error("Assertion failed: " + fmt(a));
      },
      writable: true,
      configurable: true,
    },
  });
  g.console = console;
  Object.defineProperty(g, "_l", { value: {}, writable: true });
  for (const k of Object.keys(ET)) g[k] = (...a) => ET[k].apply(g, a);

  // --- storage: window.localStorage lives in one JSON file per origin (the natives own the origin,
  // the file and the byte count); window.sessionStorage is this document's alone. Both keep
  // insertion order like the spec, hold strings only, and throw QuotaExceededError past QUOTA.
  const QUOTA = n.storageQuota;
  const makeStorage = (persistent) => {
    const data = new Map();
    let loaded = false;
    const quota = () => {
      const e = new Error("the storage quota has been exceeded");
      e.name = "QuotaExceededError";
      return e;
    };
    const load = () => {
      if (loaded) return;
      loaded = true;
      if (!persistent) return;
      const text = n.storeLoad();
      if (!text) return;
      try {
        const o = JSON.parse(text);
        // Seed the native map with the file's items, in insertion order. The caps are not re-checked:
        // a store that was written under them must load even if another origin has grown since.
        for (const k of Object.keys(o)) n.storeSet(k, String(o[k]), false, false);
      } catch (_) {
        // A file we cannot parse is set aside once (a hand edit, a half-written file, another
        // program's clobber), so the next write cannot destroy bytes that are still recoverable by
        // hand; then it is treated as empty. The text read is handed over with it: a file another tab
        // has replaced with a good one since is not ours to move (65be427 after-promotion 2).
        n.storeAside(text);
      }
    };
    // sessionStorage's key and value bytes, kept as a running total so a write counts its own bytes
    // and not the whole store.
    let total = 0;
    const itemBytes = (k, v) => n.storeBytes(k) + n.storeBytes(v);
    return {
      getItem: (k) => {
        load();
        k = String(k);
        const v = persistent
          ? n.storeGet(k)
          : data.has(k)
            ? data.get(k)
            : null;
        return v === undefined ? null : v;
      },
      setItem: (k, v) => {
        load();
        k = String(k);
        v = String(v);
        if (persistent) {
          // The native owns the map, the per-origin quota and the total cap; false is a refusal and
          // nothing changed. Writes are batched: the first is attempted now (so an unwritable
          // directory still throws here), the rest wait for the next tick or the engine's drop.
          if (!n.storeSet(k, v, true, true)) throw quota();
          return;
        }
        const next = total - (data.has(k) ? itemBytes(k, data.get(k)) : 0) + itemBytes(k, v);
        if (next > QUOTA) throw quota();
        data.set(k, v);
        total = next;
      },
      removeItem: (k) => {
        load();
        k = String(k);
        if (persistent) {
          n.storeRemove(k, true);
          return;
        }
        if (data.has(k)) total -= itemBytes(k, data.get(k));
        data.delete(k);
      },
      clear: () => {
        load();
        if (persistent) {
          n.storeClear(true);
          return;
        }
        data.clear();
        total = 0;
      },
      key: (i) => {
        load();
        const ks = persistent ? n.storeKeys() : Array.from(data.keys());
        return i >= 0 && i < ks.length ? ks[i] : null;
      },
      get length() {
        load();
        return persistent ? n.storeKeys().length : data.size;
      },
    };
  };
  g.localStorage = makeStorage(true);
  g.sessionStorage = makeStorage(false);
  // A page that adds a `storage` listener asks the native to watch this origin's file: the engine
  // polls it on each clean tick and calls __meow.storageChanged with another tab's changed keys.
  // Pages that never ask have nothing polled.
  let storageWatched = false;
  const windowAddEventListener = g.addEventListener;
  g.addEventListener = (type, listener, options) => {
    windowAddEventListener(type, listener, options);
    if (!storageWatched && String(type) === "storage" &&
        (typeof listener === "function" || (listener && typeof listener.handleEvent === "function"))) {
      storageWatched = true;
      n.watchStorage();
    }
  };
  // F013 (D90): the components a page reads off `location` — `location.search` is what a page feeds to
  // URLSearchParams. One parse per distinct href, like a browser's cached location object.
  // P2-5: `pushState`/`replaceState` move `location` without a navigation, so the components come from
  // the current history entry (`hrefNow`), not the load URL.
  // A browser keeps at most 50 session-history entries per document: the cap stops a page's push loop
  // from growing the array, every stored state and its strings until the tab dies.
  const HISTORY_MAX = 50;
  // bounded: HISTORY_MAX (50), shift() past it
  const histEntries = [{ state: null, href: null }];
  let histAt = 0;
  const hrefNow = () => histEntries[histAt].href ?? n.getHref();
  let histHref = "";
  let histParts = null;
  const partsNow = () => {
    const href = hrefNow();
    if (histParts === null || histHref !== href) {
      histHref = href;
      histParts = n.urlParts(href, "");
    }
    return histParts;
  };
  // The fragment `href` names, without its `#`; no fragment and the bare `#` both read "" (as
  // `location.hash` reads them), so a move between those two fires no `hashchange`.
  const fragmentOf = (href) => {
    const at = String(href).indexOf("#");
    return at < 0 ? "" : String(href).slice(at + 1);
  };
  // One `hashchange` event on the window, carrying the absolute URLs the fragment moved between.
  const hashChange = (oldURL, newURL) => new Ev("hashchange", {
    cancelable: false, bubbles: false, target: g, oldURL, newURL,
  });
  const loc = {
    get href() { return hrefNow(); },
    set href(v) { n.navigate(String(v), false); },
    assign(v) { n.navigate(String(v), false); },
    // P2-5: `replace` takes the current history entry's place, so a script that redirects at load time
    // does not leave the redirecting page behind it.
    replace(v) { n.navigate(String(v), true); },
    // A reload is a GET of the document on screen, not of a URL a `pushState` left in the history: the
    // entry may name a fragment or a query the shell never fetched.
    reload() { n.navigate(n.getHref(), false); },
    get protocol() { return partsNow()[1]; },
    get hostname() { return partsNow()[2]; },
    get port() { return partsNow()[3]; },
    get host() { return partsNow()[4]; },
    get pathname() { return partsNow()[5]; },
    get search() { return partsNow()[6]; },
    // A bare `#` is an empty fragment, and a browser reads it back as "".
    get hash() { const h = partsNow()[7]; return h === "#" ? "" : h; },
    // The fragment setter every router, in-page anchor and tab strip assigns through. The URL change is
    // the one a clicked `#link` makes, queued like `location.href` so the shell scrolls the document it
    // has instead of fetching one (a fragment of the page on screen is not a load). The entry records
    // the new URL the way `pushState` does, because no load follows to reset `location`; an empty value
    // clears the fragment — leaving the bare `#` a browser leaves — and the value already set changes
    // nothing.
    set hash(v) {
      const text = String(v);
      const hash = text === "" ? "" : "#" + text.replace(/^#/, "");
      const now = partsNow()[7] === "#" ? "" : partsNow()[7];
      if (hash === now) return;
      const oldURL = hrefNow();
      const href = oldURL.split("#")[0] + (hash === "" ? "#" : hash);
      history.pushState(null, "", href);
      n.navigateFragment(href);
      // One `hashchange`, on the timer list so it runs after this script, as a browser fires it; an
      // equal value returned above and fires nothing.
      addTimer(() => walk(hashChange(oldURL, href), [g]), 0, false, []);
    },
    get origin() { return partsNow()[8]; },
    toString() { return hrefNow(); },
  };
  // P2-5: `location = url` is the most common script redirect. A plain data property was replaced by the string
  // and navigated nowhere; an accessor on the global keeps the object and makes the assignment a navigation.
  Object.defineProperty(g, "location", {
    get: () => loc,
    set: (v) => { n.navigate(String(v), false); },
    enumerable: true,
    configurable: true,
  });
  g.Event = Ev;
  g.DOMRect = DOMRect;
  g.DOMRectReadOnly = DOMRectReadOnly;
  g.NodeFilter = NodeFilter;
  g.TreeWalker = TreeWalker;
  // The synthetic-event constructors a page builds to dispatch at a control (alpha item 7's script
  // side): each is an `Ev`, so `dispatchEvent` takes it, and carries the init members and defaults
  // the spec defines. The base copies every init member, as `Event` already does.
  class UIEvent extends Ev {
    constructor(type, init = {}) {
      super(type, init);
      this.view = init.view ?? null;
      this.detail = init.detail ?? 0;
    }
    initUIEvent(type, bubbles, cancelable, view, detail) {
      this.initEvent(type, bubbles, cancelable);
      this.view = view ?? null;
      this.detail = detail | 0;
    }
  }
  class MouseEvent extends UIEvent {
    constructor(type, init = {}) {
      super(type, init);
      this.detail = init.detail ?? 0;
      this.screenX = init.screenX ?? 0;
      this.screenY = init.screenY ?? 0;
      this.clientX = init.clientX ?? 0;
      this.clientY = init.clientY ?? 0;
      this.ctrlKey = !!init.ctrlKey;
      this.shiftKey = !!init.shiftKey;
      this.altKey = !!init.altKey;
      this.metaKey = !!init.metaKey;
      this.button = init.button ?? 0;
      this.buttons = init.buttons ?? 0;
      this.relatedTarget = init.relatedTarget ?? null;
    }
    // The legacy positional form old click simulators call on a `createEvent("MouseEvents")` result.
    initMouseEvent(type, bubbles, cancelable, view, detail, screenX, screenY, clientX, clientY,
      ctrlKey, altKey, shiftKey, metaKey, button, relatedTarget) {
      this.initUIEvent(type, bubbles, cancelable, view, detail);
      this.screenX = screenX | 0;
      this.screenY = screenY | 0;
      this.clientX = clientX | 0;
      this.clientY = clientY | 0;
      this.ctrlKey = !!ctrlKey;
      this.altKey = !!altKey;
      this.shiftKey = !!shiftKey;
      this.metaKey = !!metaKey;
      this.button = button | 0;
      this.relatedTarget = relatedTarget ?? null;
    }
  }
  // `PointerEvent` (Pointer Events): a `MouseEvent` with the pointer's id, kind and contact. The
  // shell's own presses are the one mouse pointer, id 1 and primary.
  class PointerEvent extends MouseEvent {
    constructor(type, init = {}) {
      super(type, init);
      this.pointerId = init.pointerId ?? 0;
      this.pointerType = init.pointerType == null ? "" : String(init.pointerType);
      this.isPrimary = !!init.isPrimary;
      this.width = init.width ?? 1;
      this.height = init.height ?? 1;
      this.pressure = init.pressure ?? 0;
      this.tangentialPressure = init.tangentialPressure ?? 0;
      this.tiltX = init.tiltX ?? 0;
      this.tiltY = init.tiltY ?? 0;
      this.twist = init.twist ?? 0;
    }
    getCoalescedEvents() { return [this]; }
    getPredictedEvents() { return []; }
  }
  // `WheelEvent` (UI Events): a `MouseEvent` with the turn's deltas. The shell's own wheel events
  // count in pixels (`DOM_DELTA_PIXEL`), as Chromium's do.
  class WheelEvent extends MouseEvent {
    constructor(type, init = {}) {
      super(type, init);
      this.deltaX = Number(init.deltaX ?? 0);
      this.deltaY = Number(init.deltaY ?? 0);
      this.deltaZ = Number(init.deltaZ ?? 0);
      this.deltaMode = init.deltaMode ?? 0;
    }
  }
  for (const [k, v] of [["DOM_DELTA_PIXEL", 0], ["DOM_DELTA_LINE", 1], ["DOM_DELTA_PAGE", 2]]) {
    Object.defineProperty(WheelEvent, k, { value: v, enumerable: true });
    Object.defineProperty(WheelEvent.prototype, k, { value: v, enumerable: true });
  }
  class KeyboardEvent extends UIEvent {
    constructor(type, init = {}) {
      super(type, init);
      this.key = init.key == null ? "" : String(init.key);
      this.code = init.code == null ? "" : String(init.code);
      this.location = init.location ?? 0;
      this.repeat = !!init.repeat;
      this.isComposing = !!init.isComposing;
      this.ctrlKey = !!init.ctrlKey;
      this.shiftKey = !!init.shiftKey;
      this.altKey = !!init.altKey;
      this.metaKey = !!init.metaKey;
      this.keyCode = init.keyCode ?? 0;
      this.charCode = init.charCode ?? 0;
    }
  }
  class FocusEvent extends UIEvent {
    constructor(type, init = {}) {
      super(type, init);
      this.relatedTarget = init.relatedTarget ?? null;
    }
  }
  class StorageEvent extends Ev {
    constructor(type, init = {}) {
      super(type, init);
      this.key = init.key ?? null;
      this.oldValue = init.oldValue ?? null;
      this.newValue = init.newValue ?? null;
      this.url = init.url ?? "";
      this.storageArea = init.storageArea ?? null;
    }
  }
  g.UIEvent = UIEvent;
  g.MouseEvent = MouseEvent;
  g.PointerEvent = PointerEvent;
  g.WheelEvent = WheelEvent;
  g.KeyboardEvent = KeyboardEvent;
  g.FocusEvent = FocusEvent;
  g.StorageEvent = StorageEvent;
  // No network timings exist for a page loaded by this build, so `timeOrigin` is the epoch millisecond
  // this engine started — the prelude is evaluated once, when the document's engine is created — and
  // every `timing` mark is that origin. A load-time beacon reading `performance.timing.responseStart`
  // (issue #8) gets a number instead of throwing. No entry is recorded: a page that marks a thousand
  // times stores nothing and reads empty arrays back.
  const timeOrigin = Date.now();
  g.performance = {
    now: () => n.now(),
    timeOrigin,
    timing: {
      navigationStart: timeOrigin,
      fetchStart: timeOrigin,
      requestStart: timeOrigin,
      responseStart: timeOrigin,
      responseEnd: timeOrigin,
      domContentLoadedEventEnd: timeOrigin,
      loadEventEnd: timeOrigin,
    },
    getEntriesByType: () => [],
    getEntriesByName: () => [],
    getEntries: () => [],
    navigation: { type: 0, redirectCount: 0 },
    // The spec's entry objects: this build stores nothing, but the call still returns the entry a page
    // reads (`performance.mark('x').startTime` is a number instead of a throw).
    mark(name) {
      return {
        name: String(name === undefined ? "" : name),
        entryType: "mark",
        startTime: n.now(),
        duration: 0,
      };
    },
    measure(name) {
      return {
        name: String(name === undefined ? "" : name),
        entryType: "measure",
        startTime: 0,
        duration: 0,
      };
    },
    toJSON() { return { timeOrigin }; },
    clearMarks() {},
    clearMeasures() {},
  };
  // `window.getSelection()` (D49): the selection blitz-dom keeps is what Ctrl+C copies, so the object
  // reads the document's selected text on demand — a field read, no style or layout pass — and clears
  // it through the document. `rangeCount` and `isCollapsed` count the selection's ranges, not its
  // text: a selection made only of inline boxes (a control, an image) is still one range, and a page
  // reading them in a timer cannot be made to pay for building the text per read. Nodes and offsets
  // are out of scope, so there is no anchorNode or getRangeAt (a caller wanting one gets `undefined`,
  // as a member this build does not have).
  const selection = {
    toString: () => n.selectedText() ?? "",
    get rangeCount() { return n.hasSelection() ? 1 : 0; },
    get isCollapsed() { return !n.hasSelection(); },
    removeAllRanges() { n.clearSelection(); },
  };
  g.getSelection = () => selection;
  // getComputedStyle (M6). The element's inline `style` attribute answers first, as the raw string it
  // holds; a property it does not name is the document's resolved style from the pass the first frame
  // runs, so the page's first script run sees only the inline style and the initial fallback while
  // timers and event handlers see the resolved values (a `display: none` subtree is resolved on
  // demand). A detached node has no resolved style, so it keeps the initial `display` (inline for
  // phrasing tags, block for the rest) and `visibility`; an unknown property is "". The split on `;`
  // ignores a `;` inside a quoted value.
  // bounded: constant
  const PHRASING = new Set(["a", "abbr", "b", "bdi", "bdo", "br", "cite", "code", "em", "font", "i", "img",
    "input", "kbd", "label", "mark", "q", "s", "samp", "select", "small", "span", "strong", "sub", "sup",
    "textarea", "time", "u", "var", "button"]);
  const computedValue = (el, prop) => {
    prop = String(prop).toLowerCase();
    for (const d of (n.getAttr(el._id, "style") || "").split(";")) {
      const at = d.indexOf(":");
      if (at > 0 && d.slice(0, at).trim().toLowerCase() === prop) {
        return d.slice(at + 1).replace(/!\s*important\s*$/i, "").trim();
      }
    }
    const resolved = n.computedStyle(el._id, prop);
    if (resolved !== "") return resolved;
    if (prop === "display") return PHRASING.has(n.tag(el._id)) ? "inline" : "block";
    if (prop === "visibility") return "visible";
    return "";
  };
  g.getComputedStyle = (el) => {
    if (!(el instanceof Element)) throw new TypeError("getComputedStyle: argument 1 is not an Element");
    const own = { getPropertyValue: (name) => computedValue(el, name) };
    return new Proxy(own, {
      get: (t, p) => (p in t || typeof p !== "string" ? t[p] : computedValue(el, kebab(p))),
      set: () => true, // read-only: a write is ignored, not thrown
    });
  };
  // The Permissions API, as a feature-detection target. This browser can grant nothing — there is no
  // geolocation, notifications or camera — so every query answers "denied", which is the truth; a page
  // that checks `navigator.permissions.query({name: 'geolocation'})` before using the feature then runs
  // its fallback instead of losing the rest of its script to a TypeError. `change` is accepted and never
  // fires: no state this browser reports ever changes. A descriptor with no usable `name` is a
  // TypeError, as the spec's `query` has it.
  class PermissionStatus {
    constructor(name) { this._n = name; }
    get name() { return this._n; }
    get state() { return "denied"; }
    addEventListener(t, f, o) { ET.addEventListener.call(this, t, f, o); }
    removeEventListener(t, f, o) { ET.removeEventListener.call(this, t, f, o); }
  }
  g.PermissionStatus = PermissionStatus;
  const permissions = {
    query(descriptor) {
      const name = descriptor && descriptor.name;
      if (typeof name !== "string" || name === "") {
        return Promise.reject(new TypeError("the descriptor names no permission"));
      }
      return Promise.resolve(new PermissionStatus(name));
    },
  };
  // F011 failure 4 (D77): a browser's `navigator`, so a bundle that feature-detects it (or reads
  // `userAgent`) runs. `userAgent` is exactly the string every request sends (D52), from one native.
  const userAgent = n.userAgent();
  // A beacon's cap is 64 KiB of the body's UTF-8 bytes, so a non-ASCII string is measured by what it
  // encodes to, not by its UTF-16 length.
  const utf8Bytes = (s) => {
    let bytes = 0;
    for (const ch of s) {
      const cp = ch.codePointAt(0);
      bytes += cp < 0x80 ? 1 : cp < 0x800 ? 2 : cp < 0x10000 ? 3 : 4;
    }
    return bytes;
  };
  // `fetchStart`'s last argument: bit 1 says the body is packed one byte per code unit (a `Blob` or
  // `File` part), bit 2 says the response is nobody's to read (a beacon), bit 4 says the request
  // carries no cookies and keeps none (`credentials: "omit"`). The native's `FETCH_BINARY_BODY`,
  // `FETCH_IGNORE_RESPONSE` and `FETCH_OMIT_CREDENTIALS` are the same three bits.
  const FETCH_BINARY_BODY = 1;
  const FETCH_IGNORE_RESPONSE = 2;
  const FETCH_OMIT_CREDENTIALS = 4;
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
    permissions,
    // A page's fire-and-forget POST — what an unload hook has only this one way to send (D220) — as a
    // `text/plain` body over the existing fetch thread. Same-origin targets only: this build's fetch
    // refuses a cross-origin request, and that refusal answers false. Over 64 KiB, or refused by
    // `fetchStart`, nothing is sent. The last argument tells the thread to ignore the response: the
    // thread skips decoding it and the poller drops it, so the page keeps no id in `FETCHES` and is not
    // woken as if a response had arrived. The native's own in-flight entry is what bounds the request,
    // and the document going away does not abort it.
    sendBeacon(url, data) {
      // A FormData body is the URL-encoded pairs a form submission sends; anything else is the
      // `text/plain` body this beacon has always sent. A beacon keeps that urlencoded handling — a
      // Blob or File entry is its string form there; only fetch's multipart body carries a Blob's
      // bytes.
      const form = data instanceof FormData;
      const body = form
        ? Array.from(data).map(([k, v]) => formEnc(k) + "=" + formEnc(v)).join("&")
        : data == null ? null : String(data);
      if (body !== null && utf8Bytes(body) > 64 * 1024) return false;
      // `connect-src` (or its `default-src` fallback) refuses the target here, before `fetchStart`:
      // no thread and no request. A beacon reports a refusal as false, as it does a cross-origin one.
      // The URL judged is the resolved one, so the policy sees what the request will ask.
      const target = resolveFetchUrl(url);
      if (n.connectAllowed(target) === false) return false;
      const refused = n.fetchStart(++fetchSeq, target, "POST", [
        "Content-Type",
        form ? "application/x-www-form-urlencoded" : "text/plain;charset=UTF-8",
      ], body, FETCH_IGNORE_RESPONSE);
      return refused == null;
    },
  };

  // F013 (D90): `URL` and `URLSearchParams`, which mozilla.org's bundles build and did not find. The
  // parsing is the loader's own (`n.urlParts`/`n.urlSet`, the `url` crate), so a page cannot see a URL
  // the shell would fetch differently; this file only decides what the class looks like.
  const formEnc = (s) =>
    encodeURIComponent(String(s))
      .replace(/%20/g, "+")
      .replace(/[!'()~]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase());
  // `+` is a space, and percent escapes decode. A string with a broken escape (`%zz`, or bytes that
  // are not UTF-8) still gets both: each run of escapes that decodes is decoded, and only a run that
  // does not stays as written, as a browser's form decoding leaves it.
  const formDec = (s) => {
    const spaced = s.replace(/\+/g, " ");
    try { return decodeURIComponent(spaced); } catch (_) {
      return spaced.replace(/(?:%[0-9A-Fa-f]{2})+/g, (run) => {
        try { return decodeURIComponent(run); } catch (_) { return run; }
      });
    }
  };
  // A `FormData` fetch body is multipart, as a browser sends it: one part per entry and a boundary the
  // header names. The name escaping and CRLF normalisation are the shell form encoder's (`encode_form`
  // in crates/meow-shell/src/interact.rs), so a page-controlled name cannot break the framing; the
  // encoding is one bounded pass over the entries the FormData holds. A Blob or File value is one
  // binary part — its File name (else `blob`), its type (else `application/octet-stream`) and its
  // bytes as they are — while a string entry stays a text part. `fetchStart` takes the body as a JS
  // string, so a body that holds a Blob is packed one byte per code unit here and the native reads
  // those code units back as bytes (`unpack_binary_body` in lib.rs); the second value says which.
  let multipartSeq = 0;
  const multipartName = (name) =>
    name.replace(/%/g, "%25").replace(/"/g, "%22").replace(/[\r\n]/g, " ");
  const multipartCrlf = (text) =>
    text.replace(/\r\n/g, "\n").replace(/\r/g, "\n").replace(/\n/g, "\r\n");
  const MULTIPART_BYTE_CHUNK = 4096;
  // One code unit per byte; `fromCharCode.apply` takes a bounded argument list, so the bytes are
  // handed over in fixed chunks.
  const packedBytes = (bytes) => {
    let out = "";
    for (let i = 0; i < bytes.length; i += MULTIPART_BYTE_CHUNK) {
      out += String.fromCharCode.apply(null, bytes.subarray(i, i + MULTIPART_BYTE_CHUNK));
    }
    return out;
  };
  const multipartBody = (data, boundary) => {
    const entries = Array.from(data);
    if (entries.every(([, value]) => !(value instanceof Blob))) {
      let body = "";
      for (const [name, value] of entries) {
        body += "--" + boundary + "\r\nContent-Disposition: form-data; name=\"" +
          multipartName(name) + "\"\r\n\r\n" + multipartCrlf(value) + "\r\n";
      }
      return [body + "--" + boundary + "--\r\n", false];
    }
    const encoder = new TextEncoder();
    const pack = (text) => packedBytes(encoder.encode(text));
    const chunks = [];
    for (const [name, value] of entries) {
      if (value instanceof Blob) {
        const filename = value instanceof File ? String(value.name) : "blob";
        // `blobType` again, not just at construction: `_type` is a plain property a script can
        // overwrite with a line break, and that must not reach the part's header.
        chunks.push(pack("--" + boundary + "\r\nContent-Disposition: form-data; name=\"" +
          multipartName(name) + "\"; filename=\"" + multipartName(filename) +
          "\"\r\nContent-Type: " + (blobType(value.type) || "application/octet-stream") + "\r\n\r\n"));
        chunks.push(packedBytes(blobOf(value)));
        chunks.push("\r\n");
      } else {
        chunks.push(pack("--" + boundary + "\r\nContent-Disposition: form-data; name=\"" +
          multipartName(name) + "\"\r\n\r\n" + multipartCrlf(value) + "\r\n"));
      }
    }
    chunks.push(pack("--" + boundary + "--\r\n"));
    return [chunks.join(""), true];
  };
  const multipartBoundary = () => {
    multipartSeq += 1;
    return "----meow" + Math.random().toString(16).slice(2, 10) + "-" + multipartSeq.toString(16);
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
  // A browser's `new URL('bad')` throws a TypeError; the native throws a plain Error (P2-15).
  const urlParts = (input, base) => {
    try { return n.urlParts(input, base); } catch (_) { throw new TypeError("Invalid URL: " + input); }
  };
  // U8: with no base the input must itself be absolute, as in a browser; the native would resolve a relative
  // one against the document and call it a URL.
  const absoluteOrThrow = (input) => {
    if (!/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(String(input).trim())) throw new TypeError("Invalid URL: " + input);
  };
  class URL {
    constructor(input, base) {
      if (base == null) absoluteOrThrow(input);
      this._p = urlParts(String(input), base == null ? "" : String(base));
      this._sp = null;
    }
    _set(field, v) { this._p = urlParts(n.urlSet(this._p[0], field, String(v)), ""); }
    get href() { return this._p[0]; }
    set href(v) {
      absoluteOrThrow(v);
      this._p = urlParts(String(v), "");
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
  // `window.isSecureContext`: the trustworthy-origin gate a page puts in front of its crypto,
  // clipboard and service-worker code. https, file and the loopback hosts are potentially
  // trustworthy; plain http elsewhere is not, and an address that does not parse has no origin to
  // trust. An accessor, not a value: the prelude is evaluated against the placeholder document,
  // before the real one is swapped in (`Js::enter`), so the URL is read when the page asks.
  const isSecureHref = (href) => {
    let u;
    try { u = new URL(href); } catch (_) { return false; }
    if (u.protocol === "https:" || u.protocol === "file:") return true;
    if (u.protocol !== "http:") return false;
    return ["localhost", "127.0.0.1", "[::1]", "::1"].includes(u.hostname);
  };
  Object.defineProperty(g, "isSecureContext", {
    get: () => isSecureHref(n.getHref()),
    enumerable: true,
    configurable: true,
  });

  // Runs one custom element reaction like an event handler: its own script slice (`n.budget`, capped by
  // the page's deadline) and a throw logged, never out of the operation that triggered it.
  const ceCall = (el, name, args) => {
    try {
      const f = el[name];
      if (typeof f !== "function") return;
      n.budget();
      f.apply(el, args);
    } catch (e) {
      n.err(name, errText(e));
    }
  };
  // Calls `name` on every upgraded custom element in `node`'s subtree — `node` itself first, children in
  // tree order — so an inserted or removed subtree reacts as a whole. The targets are collected before
  // any callback runs: a reaction that inserts children reacts for them itself (the appendChild
  // wrapper), so this walk must not visit them a second time. Iterative, so a deep tree costs heap;
  // only the subtree a script just inserted or removed is walked, never the document.
  const ceTree = (node, name) => {
    const hit = [];
    // Node ids and the document's own children, not `childNodes` or `nodeType`, which a page can
    // replace on any node.
    const stack = [idOf(node)];
    while (stack.length) {
      const id = stack.pop();
      if (n.kind(id) !== 1) continue;
      const w = wrap(id);
      if (ceClass.has(w)) hit.push(w);
      const kids = n.kids(id);
      for (let i = kids.length - 1; i >= 0; i -= 1) stack.push(kids[i]);
    }
    // An earlier reaction may have moved a collected element: one taken out of the document hears no
    // connectedCallback, and one put back hears no disconnectedCallback.
    const connecting = name === "connectedCallback";
    for (const w of hit) if (w.isConnected === connecting) ceCall(w, name, []);
  };

  // A minimal `customElements` in the JS prelude: defining a name makes every element with that tag,
  // now or created later, take the class's prototype and runs the class's constructor once on it.
  // `connectedCallback` runs on those already in the document and on an upgraded element inserted into
  // it; `disconnectedCallback` runs once when an upgraded element leaves the document (`removeChild`,
  // `replaceChild`); `observedAttributes` is read once per class here and `attributeChangedCallback`
  // hears those names from setAttribute/removeAttribute.
  g.customElements = {
    define(name, ctor) {
      name = String(name);
      if (!/^[a-z][a-z0-9._]*-[a-z0-9._-]*$/.test(name)) throw new SyntaxError("invalid custom element name " + name);
      if (typeof ctor !== "function") throw new TypeError("the constructor is not a function");
      if (ce.has(name)) throw new Error("custom element already defined: " + name);
      if (!HTMLElement.prototype.isPrototypeOf(ctor.prototype)) throw new TypeError("the class must extend HTMLElement");
      // Read once per class: a getter runs here, not once per element or per change, and its entries
      // are lowercased like the attribute names the DOM stores. A getter that throws observes nothing
      // and is logged, so the script that defined the class keeps running.
      if (!ceObserved.has(ctor)) {
        const observed = new Set();
        try {
          const list = ctor.observedAttributes;
          if (list != null) for (const a of list) observed.add(String(a).toLowerCase());
        } catch (e) {
          n.err("observedAttributes", errText(e));
        }
        ceObserved.set(ctor, observed);
      }
      ce.set(name, ctor);
      // A valid name may hold a `.`, which a type selector reads as a class, so it is escaped (the rest of the
      // name grammar is identifier-safe). The tag is compared again, so a selector that matched more than the
      // name can never upgrade another element (C1).
      const sel = name.replace(/\./g, "\\.");
      for (const el of document.querySelectorAll(sel)) {
        if (el.tagName.toLowerCase() !== name) continue;
        Object.setPrototypeOf(el, ctor.prototype);
        constructElement(el, ctor);
        ceCall(el, "connectedCallback", []);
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

  // F013: `window.matchMedia`, the query mozilla.org's animation module builds `allowsMotion`
  // from. `matches` asks the native each time, so a scheme the shell changes later is seen.
  // `mqls` holds the lists that can hear `change` right now, with the answer each last saw, so a
  // `matchMedia()` call a page makes and drops stays collectable. It lives in this document's own
  // prelude, so a page that is gone keeps nothing.
  // bounded: a list leaves with its last change listener; MEMORY_LIMIT ends a page that only adds them.
  const mqls = new Set();
  // A list joins the walk only once it can hear `change`, with the answer as of now (not as of
  // construction), so a list made inside the walk never fires in the walk that made it.
  const hear = (mq) => {
    if (mq._watched) return;
    mq._watched = true;
    mq._last = n.mediaMatches(mq.media);
    mqls.add(mq);
  };
  // A list that cannot hear `change` any more leaves the walk: a component that mounts and unmounts
  // its listener must not grow the walk once per mount. A `{once: true}` listener leaves the same
  // way when its fire takes it off `_l`.
  const stillHears = (mq) =>
    typeof mq._on === "function" || !!(mq._l && mq._l.change && mq._l.change.length);
  const forget = (mq) => {
    if (!mq._watched || stillHears(mq)) return;
    mq._watched = false;
    mqls.delete(mq);
  };
  // An own accessor, because `invoke` reads `onX` only through hasOwnProperty. The functions are
  // shared, so no closure cycle; clearing it drops the list, as removing the last listener does.
  const onchangeDesc = {
    get() { return this._on; },
    set(f) { this._on = f; if (typeof f === "function") hear(this); else forget(this); },
    enumerable: true,
    configurable: true,
  };
  class MediaQueryList {
    constructor(media) {
      this.media = String(media);
      this._on = null;
      Object.defineProperty(this, "onchange", onchangeDesc);
    }
    get matches() { return n.mediaMatches(this.media); }
    addEventListener(type, fn, opts) {
      ET.addEventListener.call(this, type, fn, opts);
      // Register on a listener that was really added: a non-function or a duplicate adds none, and
      // a page that calls this on a dropped list must not grow the walk.
      if (String(type) === "change" && this._l && this._l.change && this._l.change.length) hear(this);
    }
    removeEventListener(type, fn, opts) {
      ET.removeEventListener.call(this, type, fn, opts);
      if (String(type) === "change") forget(this);
    }
    addListener(fn) { this.addEventListener("change", fn); }
    removeListener(fn) { this.removeEventListener("change", fn); }
    dispatchEvent(ev) { return ET.dispatchEvent.call(this, ev); }
  }
  g.MediaQueryList = MediaQueryList;
  g.matchMedia = (query) => new MediaQueryList(query);
  // The window's scheme changed (Ctrl+Shift+D). The event loop calls this on its next tick, never
  // the caller that set the scheme: each list's answer is asked again, and only a flip fires one
  // `change` — `onchange` first, then the listeners, through the same helpers any event uses.
  const mediaSchemeChanged = () => {
    for (const mq of mqls) {
      // A `{once: true}` handler took its listener off during an earlier fire: the list goes too.
      if (!stillHears(mq)) {
        mq._watched = false;
        mqls.delete(mq);
        continue;
      }
      const now = n.mediaMatches(mq.media);
      if (now === mq._last) continue;
      mq._last = now;
      mq.dispatchEvent(new Ev("change", { matches: now, media: mq.media }));
    }
  };

  // --- fetch: the request runs on a Rust thread and the promise settles when the event loop polls for
  // it (`Js::poll_fetches`), so a page never blocks the UI on the network. Same origin only for now; a
  // refusal is a rejected promise, like a network failure.
  class Headers {
    // `init` is what a page passes (nothing, a Headers, an array of pairs, or an object) or the flat
    // `[k, v, k, v]` list the natives build (P2-15).
    constructor(init) {
      this._m = new Map();
      if (init == null) return;
      if (init instanceof Headers) init.forEach((v, k) => this.append(k, v));
      else if (Array.isArray(init)) {
        if (init.length && Array.isArray(init[0])) for (const [k, v] of init) this.append(k, v);
        else for (let i = 0; i + 1 < init.length; i += 2) this.append(init[i], init[i + 1]);
      } else for (const k of Object.keys(init)) this.append(k, init[k]);
    }
    append(k, v) {
      k = String(k).toLowerCase();
      v = String(v);
      this._m.set(k, this._m.has(k) ? this._m.get(k) + ", " + v : v);
    }
    set(k, v) { this._m.set(String(k).toLowerCase(), String(v)); }
    delete(k) { this._m.delete(String(k).toLowerCase()); }
    get(n) { const v = this._m.get(String(n).toLowerCase()); return v === undefined ? null : v; }
    has(n) { return this._m.has(String(n).toLowerCase()); }
    forEach(fn, self) { for (const [k, v] of this._m) fn.call(self, v, k, this); }
    keys() { return Array.from(this._m.keys()); }
    values() { return Array.from(this._m.values()); }
    entries() { return Array.from(this._m.entries()); }
  }
  // `Response.formData()` reads the body as `form-data`: URL-encoded pairs split and decoded as
  // `URLSearchParams` does, or a multipart/form-data body whose text parts come from each
  // Content-Disposition `name`. A `filename=` parameter is accepted and its value stays the part's
  // string text; other part headers are ignored, as are anything before the first boundary and the
  // epilogue after the closing one. Every scan is one pass over the bounded body string.
  const formDataUrlEncoded = (body) => {
    const fd = new FormData();
    // A body is not a query: a leading `?` belongs to the first key.
    for (const part of body.split("&")) {
      if (!part) continue;
      const i = part.indexOf("=");
      if (i < 0) fd.append(formDec(part), "");
      else fd.append(formDec(part.slice(0, i)), formDec(part.slice(i + 1)));
    }
    return fd;
  };
  // A Content-Disposition parameter, quoted (with backslash escapes) or unquoted, or null.
  const dispositionParam = (value, wanted) => {
    let at = 0;
    while (at < value.length) {
      while (at < value.length && (value[at] === ";" || value[at] === " " || value[at] === "\t")) at += 1;
      const start = at;
      while (at < value.length && value[at] !== "=" && value[at] !== ";") at += 1;
      const key = value.slice(start, at).trim().toLowerCase();
      if (value[at] !== "=") continue;
      at += 1;
      while (at < value.length && (value[at] === " " || value[at] === "\t")) at += 1;
      let v;
      if (value[at] === '"') {
        at += 1;
        v = "";
        while (at < value.length && value[at] !== '"') {
          if (value[at] === "\\" && at + 1 < value.length) at += 1;
          v += value[at];
          at += 1;
        }
        if (at < value.length) at += 1;
      } else {
        const from = at;
        while (at < value.length && value[at] !== ";") at += 1;
        v = value.slice(from, at).trim();
      }
      if (key === wanted) return v;
    }
    return null;
  };
  const headerBoundary = (header) => {
    for (const param of header.split(";").slice(1)) {
      const eq = param.indexOf("=");
      if (eq < 0 || param.slice(0, eq).trim().toLowerCase() !== "boundary") continue;
      let v = param.slice(eq + 1).trim();
      if (v.length >= 2 && v.startsWith('"') && v.endsWith('"')) v = v.slice(1, -1);
      return v;
    }
    return null;
  };
  const formDataMultipart = (body, boundary) => {
    if (!boundary) throw new TypeError("multipart/form-data has no boundary");
    const fd = new FormData();
    // A delimiter is CRLF, `--` and the boundary (RFC 2046): a CRLF goes in front of the body so the
    // first one matches too, and a value holding `--` or the boundary's own letters is never split.
    const sections = ("\r\n" + multipartCrlf(body)).split("\r\n--" + boundary);
    let closed = false;
    for (let i = 1; i < sections.length; i += 1) {
      let section = sections[i];
      if (section.startsWith("--")) {
        closed = true;
        break;
      }
      // Spaces and tabs may pad a boundary line before its CRLF.
      section = section.replace(/^[ \t]+/, "");
      if (!section.startsWith("\r\n")) throw new TypeError("multipart body is malformed");
      section = section.slice(2);
      const split = section.indexOf("\r\n\r\n");
      if (split < 0) throw new TypeError("multipart body is malformed");
      let disposition = null;
      for (const line of section.slice(0, split).split("\r\n")) {
        const colon = line.indexOf(":");
        if (colon > 0 && line.slice(0, colon).trim().toLowerCase() === "content-disposition") {
          disposition = line.slice(colon + 1).trim();
          break;
        }
      }
      if (disposition === null) throw new TypeError("multipart part has no Content-Disposition");
      const name = dispositionParam(disposition, "name");
      if (name === null) throw new TypeError("multipart part has no name");
      fd.append(name, section.slice(split + 4));
    }
    if (!closed) throw new TypeError("multipart body has no closing boundary");
    return fd;
  };
  // A Response a page builds takes the spec shape `(body, init)`; the fetch thread builds one with
  // `responseFromNetwork` below, which fills the fields only a network answer has. The body is a
  // string here (the shell decodes a response before the page sees it), defaults to "", and is
  // readable once.
  class Response {
    constructor(body, init) {
      const opt = init ?? {};
      const status = opt.status === undefined ? 200 : Number(opt.status);
      this.status = status;
      this.ok = status >= 200 && status < 300;
      this.headers = new Headers(opt.headers);
      this.url = opt.url === undefined ? "" : String(opt.url);
      this.redirected = Boolean(opt.redirected);
      this._body = body == null ? "" : String(body);
      // The bytes a network body arrived as, when its text does not hold them exactly; `null` when the
      // text encoded back to UTF-8 is those bytes, which is every page-built body too.
      this._bytes = null;
    }
    // The body's bytes, used up once like `text()`: the raw bytes when they were kept, else the text
    // as UTF-8. A fresh copy each time, so a clone's reader cannot change what another sees.
    _takeBytes() {
      const raw = this._bytes;
      const t = this._body;
      this._body = null;
      return raw ? new Uint8Array(raw.slice(0)) : new TextEncoder().encode(t);
    }
    arrayBuffer() {
      if (this._body === null) return Promise.reject(new TypeError("body already used"));
      return Promise.resolve(this._takeBytes().buffer);
    }
    text() {
      if (this._body === null) return Promise.reject(new TypeError("body already used"));
      const t = this._body;
      this._body = null;
      return Promise.resolve(t);
    }
    json() { return this.text().then((t) => JSON.parse(t)); }
    // Consumes the body once, as `text()` does, before parsing; everything it cannot parse rejects
    // with a TypeError, after the body is already spent, as a browser's formData() does.
    formData() {
      if (this._body === null) return Promise.reject(new TypeError("body already used"));
      const body = this._body;
      this._body = null;
      const header = this.headers.get("content-type") || "";
      const essence = header.split(";")[0].trim().toLowerCase();
      try {
        if (essence === "application/x-www-form-urlencoded") return Promise.resolve(formDataUrlEncoded(body));
        if (essence === "multipart/form-data") return Promise.resolve(formDataMultipart(body, headerBoundary(header)));
        throw new TypeError("formData: unsupported Content-Type " + essence);
      } catch (e) {
        return Promise.reject(e instanceof TypeError ? e : new TypeError(String(e)));
      }
    }
    // The body the page already holds, as a Blob of the same bytes: the spec gives it the response's
    // Content-Type, and the body is used up once the Blob is built. Over the per-blob cap the promise
    // is rejected instead; a synchronous throw here would skip the caller's `.catch` and lose the body.
    blob() {
      if (this._body === null) return Promise.reject(new TypeError("body already used"));
      const body = this._body;
      const header = this.headers.get("content-type") || "";
      const type = header.split(";")[0].trim().toLowerCase();
      let blob;
      try {
        blob = new Blob([this._bytes ? this._bytes : body], { type: type });
      } catch (e) {
        return Promise.reject(e);
      }
      this._body = null;
      return Promise.resolve(blob);
    }
    // `bodyUsed` and `clone()`: a wrapper clones a response before parsing, so it can keep one copy
    // for a cache and read the other. The clone carries the body string and its own copy of the
    // headers, not the right to read the body once — each copy consumes its own, and no second
    // request is sent. `clone()` throws once the body was used, as a browser's `TypeError` does.
    get bodyUsed() { return this._body === null; }
    clone() {
      if (this._body === null) throw new TypeError("body already used");
      const copy = new Response(this._body, {
        status: this.status,
        headers: this.headers,
        url: this.url,
        redirected: this.redirected,
      });
      copy._bytes = this._bytes;
      return copy;
    }
  }
  // A Response from the fetch thread's answer: the network fields are not part of the spec
  // constructor's `init` shape the page uses, so they are filled on a normal Response.
  const responseFromNetwork = (status, headers, body, url, redirected, bytes) => {
    const r = new Response(body, {});
    r._bytes = bytes instanceof ArrayBuffer ? bytes : null;
    r.status = status;
    r.ok = status >= 200 && status < 300;
    r.headers = headers;
    r.url = url;
    r.redirected = redirected;
    return r;
  };
  // bounded: MAX_PENDING_FETCHES (16), refused past, and an entry leaves when its request settles.
  const FETCHES = new Map();
  let fetchSeq = 0;
  g.Headers = Headers;
  g.Response = Response;
  g.CSS = {
    // CSSOM's "serialize an identifier": every code point is kept, hex-escaped (a control, or a digit
    // that would make the identifier invalid) or backslash-escaped, so the answer always parses as one
    // identifier. `String(value)` comes first, and a value whose conversion throws answers "" rather
    // than throwing: a selector builder must not lose the rest of its script here.
    escape(value) {
      let s;
      try { s = String(value); } catch (_) { s = ""; }
      if (s === "-") return "\\-";
      let out = "";
      for (let i = 0; i < s.length; i++) {
        const c = s.charCodeAt(i);
        if (c === 0) { out += "\ufffd"; continue; }
        const hex = "\\" + c.toString(16) + " ";
        if ((c >= 1 && c <= 0x1f) || c === 0x7f) { out += hex; continue; }
        if (i === 0 && c >= 0x30 && c <= 0x39) { out += hex; continue; }
        if (i === 1 && s.charCodeAt(0) === 0x2d && c >= 0x30 && c <= 0x39) { out += hex; continue; }
        if (c >= 0x80 || c === 0x2d || c === 0x5f || (c >= 0x30 && c <= 0x39)
            || (c >= 0x41 && c <= 0x5a) || (c >= 0x61 && c <= 0x7a)) {
          out += s[i];
          continue;
        }
        out += "\\" + s[i];
      }
      return out;
    },
    // shortcut: no CSS feature query yet; false keeps the pre-CSS-global fallback path, a real check later.
    supports() { return false; },
  };
  // A relative request input resolves against `location.href`, which reads a pushed history entry, so
  // after `pushState(state, '', '/sub/')` a sibling `fetch('x')` or `sendBeacon('x')` asks `/sub/x` as
  // in a browser. An absolute URL (a `data:` or `blob:` one included) is parsed through `new URL` and
  // normalised, and one this build cannot parse is passed through unchanged so `fetchStart` keeps its
  // "invalid url" refusal.
  function resolveFetchUrl(input) {
    const raw = String(input);
    try { return new URL(raw).href; } catch (_) {}
    try { return new URL(raw, g.location.href).href; } catch (_) { return raw; }
  }
  // --- Request: what `fetch()` is asked to send, as an object a page can build, copy and hand over.
  // `fetch(request, init)` reads its URL, method, headers, body and signal, and `init` overrides any
  // of them, as the Fetch standard's own constructor does. The body is held as given (a string or a
  // FormData), not as a stream: `body` returns it and the readers below use it up once.
  // A Request's fields live here, not on the object: `url`, `method`, `headers`, `signal`,
  // `credentials`, `mode` and `redirect` are read-only getters, as in a browser, and `fetch` reads
  // what the constructor stored, not what a page later wrote.
  const REQUEST_FIELDS = new WeakMap(); // bounded: one entry per live Request, dropped with it.
  // The boundary a Request's FormData body was given, handed from `fetch(request)` to the multipart
  // encoder under a key no page can name, so the body sent is the one the Request reads as.
  const REQUEST_BOUNDARY = Symbol("request boundary");
  // A packed body (one code unit per byte) as its bytes.
  const unpackBytes = (packed) => Uint8Array.from(packed, (c) => c.charCodeAt(0));
  class Request {
    constructor(input, init) {
      const o = init ?? {};
      const from = input instanceof Request ? input : null;
      if (from && from.bodyUsed) throw new TypeError("Request: the body was already used");
      const was = from ? REQUEST_FIELDS.get(from) : null;
      const method = String(o.method != null ? o.method : was ? was.method : "GET").toUpperCase();
      const body = o.body !== undefined ? o.body : from ? from._body : null;
      if (body != null && (method === "GET" || method === "HEAD")) {
        throw new TypeError("Request: a " + method + " request cannot have a body");
      }
      const headers = new Headers(o.headers != null ? o.headers : was ? was.headers : undefined);
      // A FormData body is multipart under a boundary of its own, which the content type names
      // unless the page set one, as a browser's Request does.
      let boundary = null;
      if (body instanceof FormData) {
        boundary = o.body === undefined && was && was.boundary ? was.boundary : multipartBoundary();
        if (!headers.has("content-type")) {
          headers.set("content-type", "multipart/form-data; boundary=" + boundary);
        }
      }
      REQUEST_FIELDS.set(this, {
        url: was ? was.url : resolveFetchUrl(input),
        method,
        headers,
        boundary,
        signal: o.signal !== undefined ? o.signal : was ? was.signal : null,
        credentials: String(o.credentials ?? (was ? was.credentials : "same-origin")),
        mode: String(o.mode ?? (was ? was.mode : "cors")),
        redirect: String(o.redirect ?? (was ? was.redirect : "follow")),
      });
      this._body = body == null ? null : body;
      this._used = false;
    }
    get url() { return REQUEST_FIELDS.get(this).url; }
    get method() { return REQUEST_FIELDS.get(this).method; }
    get headers() { return REQUEST_FIELDS.get(this).headers; }
    get signal() { return REQUEST_FIELDS.get(this).signal; }
    get credentials() { return REQUEST_FIELDS.get(this).credentials; }
    get mode() { return REQUEST_FIELDS.get(this).mode; }
    get redirect() { return REQUEST_FIELDS.get(this).redirect; }
    get body() { return this._body; }
    get bodyUsed() { return this._used; }
    // The body, used up once: `{ text }`, or `{ packed }` for a multipart body with a Blob part. A
    // FormData body is the multipart `fetch(request)` sends, under the Request's own boundary.
    _take() {
      if (this._used) return Promise.reject(new TypeError("body already used"));
      if (this._body != null) this._used = true;
      const b = this._body;
      if (b == null) return Promise.resolve({ text: "" });
      if (b instanceof FormData) {
        const [body, binary] = multipartBody(b, REQUEST_FIELDS.get(this).boundary);
        return Promise.resolve(binary ? { packed: body } : { text: body });
      }
      return Promise.resolve({ text: String(b) });
    }
    text() {
      return this._take().then((r) => (r.packed != null ? new TextDecoder().decode(unpackBytes(r.packed)) : r.text));
    }
    json() { return this.text().then((t) => JSON.parse(t)); }
    arrayBuffer() {
      return this._take().then((r) => (r.packed != null ? unpackBytes(r.packed) : new TextEncoder().encode(r.text)).buffer);
    }
    clone() {
      if (this._used) throw new TypeError("Request: the body was already used");
      return new Request(this);
    }
  }
  g.Request = Request;
  g.fetch = (input, init) => {
    // A Request passed in is what to send, and `init` overrides what it names. Its body is used up.
    if (input instanceof Request) {
      const req = input;
      if (req.bodyUsed) return Promise.reject(new TypeError("body already used"));
      const f = REQUEST_FIELDS.get(req);
      init = Object.assign(
        {
          method: f.method, headers: f.headers, body: req._body, signal: f.signal,
          credentials: f.credentials, mode: f.mode, redirect: f.redirect,
          [REQUEST_BOUNDARY]: f.boundary,
        },
        init || {},
      );
      if (req._body != null) req._used = true;
      input = f.url;
    }
    const o = init || {};
    // `mode: "same-origin"` refuses another origin before anything is sent. `redirect: "error"`
    // rejects a response that was redirected; the hop itself was already followed by the network
    // layer, which has no mode for stopping at one. `credentials: "omit"` sends no cookies and keeps
    // none; `include` and `same-origin` act as today (a cross-origin request never carries cookies).
    const mode = o.mode == null ? "cors" : String(o.mode);
    const redirectMode = o.redirect == null ? "follow" : String(o.redirect);
    const omitCredentials = o.credentials != null && String(o.credentials) === "omit";
    // `init.signal` (the AbortSignal block at the end): an aborted one sends nothing; an abort while in flight
    // rejects at once, and the result the native request still brings back is dropped by `fetchDone`.
    const signal = o.signal || null;
    if (signal && signal.aborted) return Promise.reject(signal.reason);
    const method = String(o.method == null ? "GET" : o.method).toUpperCase();
    const pairs = [];
    if (o.headers && typeof o.headers.forEach === "function") o.headers.forEach((v, k) => pairs.push(String(k), String(v)));
    else if (o.headers) for (const k of Object.keys(o.headers)) pairs.push(k, String(o.headers[k]));
    let body = o.body == null ? null : String(o.body);
    let binaryBody = false;
    if (o.body instanceof FormData) {
      // A FormData body is the multipart a form submission sends, not its string form and not the
      // urlencoded pairs; the page's own content type still wins over the one this adds.
      const boundary = o[REQUEST_BOUNDARY] || multipartBoundary();
      const multipart = multipartBody(o.body, boundary);
      body = multipart[0];
      binaryBody = multipart[1];
      if (!pairs.some((k, i) => i % 2 === 0 && String(k).toLowerCase() === "content-type")) {
        pairs.push("content-type", "multipart/form-data; boundary=" + boundary);
      }
    }
    return new Promise((resolve, reject) => {
      const id = ++fetchSeq;
      const target = resolveFetchUrl(input);
      // `connect-src` (or its `default-src` fallback) refuses the target here, before `fetchStart`:
      // no thread and no request, and the rejection is the `TypeError` a refused fetch gives. The URL
      // judged is the resolved one — the pushed `location` included — so the policy sees what the
      // request will ask, not the text the caller passed.
      if (n.connectAllowed(target) === false) {
        reject(new TypeError("blocked by Content-Security-Policy"));
        return;
      }
      let targetOrigin = null;
      try { targetOrigin = new URL(target).origin; } catch (_) {}
      // An opaque origin ("null") is the same as no other origin, not as itself.
      if (mode === "same-origin" && (targetOrigin === null || targetOrigin === "null" || targetOrigin !== g.location.origin)) {
        reject(new TypeError("fetch refused: the request's mode is same-origin"));
        return;
      }
      let refused;
      try { refused = n.fetchStart(id, target, method, pairs, body,
        (binaryBody ? FETCH_BINARY_BODY : 0) | (omitCredentials ? FETCH_OMIT_CREDENTIALS : 0)); }
      catch (e) { reject(e); return; }
      if (refused != null) { reject(new TypeError(String(refused))); return; }
      FETCHES.set(id, { resolve, reject, redirectError: redirectMode === "error" });
      if (signal && typeof signal.addEventListener === "function") {
        signal.addEventListener("abort", () => { if (FETCHES.delete(id)) reject(signal.reason); }, { once: true });
      }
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
  // An XHR's body in the shape its `responseType` asks for, as `[responseText, response]`:
  // `arraybuffer` and `blob` read the bytes, `json` parses the text (`null` when it does not parse), and
  // `""`/`text` (or a type this engine does not have, such as `document`) is the text in both.
  const xhrBody = (r, type) => {
    if (type === "arraybuffer") return r.arrayBuffer().then((b) => ["", b]);
    if (type === "blob") return r.blob().then((b) => ["", b]);
    return r.text().then((t) => {
      if (type !== "json") return [t, t];
      let parsed = null;
      try { parsed = JSON.parse(t); } catch (_) { parsed = null; }
      return ["", parsed];
    });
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
      if (body != null && this._m !== "GET" && this._m !== "HEAD") {
        // A FormData body stays a FormData, so fetch sends it as the multipart a form submission
        // sends (Blob parts included); anything else is the text XHR sends. XHR keeps that handling:
        // it hands the FormData to fetch unchanged and encodes nothing itself.
        init.body = body instanceof FormData ? body : String(body);
      }
      this._fire("loadstart");
      g.fetch(this._u, init).then(
        (r) => xhrBody(r, this.responseType).then(([t, response]) => {
          if (gen !== this._gen) return;
          this._r = r;
          this.status = r.status;
          this.statusText = STATUS_TEXT[r.status] || "";
          this._state(2);
          this._state(3);
          this.responseText = t;
          this.response = response;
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

  // --- timers: a map by id, scanned for the earliest (due, seq); the shell calls tick() from its event loop.
  // A map, so clearing one is a removal and not a scan: a page that sets and clears ten thousand stays
  // linear.
  let seq = 0;
  // bounded: fired and cleared entries leave; MAX_TIMERS_PER_TICK caps a tick, MEMORY_LIMIT the map.
  const timers = new Map();
  const addTimer = (fn, delay, repeat, args, name) => {
    if (typeof fn !== "function") {
      // A string is code: a policy without `'unsafe-eval'` refuses it and says so. This build never
      // compiles one, so either way the timer runs nothing.
      if (typeof fn === "string" && evalRefused) {
        n.err(name, "a string timer is refused by the page's Content-Security-Policy");
      }
      return 0;
    }
    delay = Math.max(Number(delay) || 0, 0);
    const t = { id: ++seq, fn, args, due: n.now() + delay, every: repeat ? Math.max(delay, 4) : 0 };
    timers.set(t.id, t);
    return t.id;
  };
  // Only the id itself clears, as the old strict comparison did: "5" is not timer 5.
  const clear = (id) => { timers.delete(id); };
  g.setTimeout = (fn, d, ...a) => addTimer(fn, d, false, a, "setTimeout");
  g.setInterval = (fn, d, ...a) => addTimer(fn, d, true, a, "setInterval");
  g.clearTimeout = g.clearInterval = g.cancelAnimationFrame = clear;
  g.requestAnimationFrame = (fn) => addTimer((...a) => fn(n.now()), 16, false, [], "requestAnimationFrame");
  // A back-to-top button or a scroll-restoration script calls these; the shell applies the y offset
  // on the next tick and clamps it to the document there. `left` is ignored (one vertical viewport)
  // and `behavior` is accepted but scrolls at once.
  // A coordinate the page named: a missing or unparsable one is 0 (a browser's "normalize none"), but a
  // number is passed as it is — NaN and ±Infinity included, so the native refuses them rather than a
  // `|| 0` quietly turning `scrollTo(0, NaN)` into a scroll to the top.
  const wantedY = (arg, y) => {
    const raw = typeof arg === "object" && arg !== null ? arg.top : y;
    return typeof raw === "number" ? raw : Number(raw) || 0;
  };
  g.scrollTo = (x, y) => n.scroll(true, wantedY(x, y));
  g.scrollBy = (x, y) => n.scroll(false, wantedY(x, y));
  // `window.scrollY` and `window.pageYOffset`: the shell's offset as of the start of the current
  // script, so a script that scrolls and reads it in the same task still sees the old number, as in a
  // browser. Both read the same value and neither has a setter: an assignment from a page changes
  // nothing.
  Object.defineProperty(g, "scrollY", {
    get: () => n.scrollY(),
    set: () => {},
    configurable: true,
  });
  Object.defineProperty(g, "pageYOffset", {
    get: () => n.scrollY(),
    set: () => {},
    configurable: true,
  });
  // The window's own `focus()`/`blur()`: statcounter's load handler calls `focus()` before it
  // listens for `blur`, and a missing one ends that script. This shell has one window, so neither
  // changes anything.
  g.focus = () => {};
  g.blur = () => {};
  // `window.scroll` is the same function, as in a browser.
  g.scroll = g.scrollTo;
  // A `requestIdleCallback` runs on this same list, one tick after it is asked for — never inside the
  // script that asked — and counts toward the same per-tick cap. Its deadline measures the tick's share
  // of a frame, the 4 ms the interval clamp keeps for the loop, so `timeRemaining()` is what is left of
  // it and never goes negative. `timeout` schedules nothing by itself in this engine (a tick always
  // comes); it decides `didTimeout`, true when the tick that ran the callback was already past it, as a
  // browser reports a callback its timeout forced in.
  const IDLE_SHARE = 4;
  g.requestIdleCallback = (fn, opts) => {
    if (typeof fn !== "function") return 0;
    const timeout = Number(opts && opts.timeout);
    const t = {
      id: ++seq,
      fn,
      args: [],
      due: n.now() + 1,
      every: 0,
      idle: true,
      timeoutAt: timeout > 0 ? n.now() + timeout : null,
    };
    timers.set(t.id, t);
    return t.id;
  };
  g.cancelIdleCallback = clear;
  g.queueMicrotask = (fn) => {
    Promise.resolve().then(() => {
      try { fn(); } catch (e) { n.err("microtask", errText(e)); }
    });
  };
  const earliest = () => {
    let b = null;
    for (const t of timers.values()) if (!b || t.due < b.due || (t.due === b.due && t.id < b.id)) b = t;
    return b;
  };
  // Runs timers due at `now`, at most MAX callbacks; only timers due at the start can fire, so a 0 ms
  // interval runs once per tick. Returns how many ran.
  const MAX = 100;

  // The interface a native event is built as: a pointer event is a `PointerEvent`, a wheel turn a
  // `WheelEvent`, a press, click, hover or move a `MouseEvent`, and anything else a plain `Event`.
  // bounded: constant
  const MOUSE_TYPES = new Set(["click", "dblclick", "mousedown", "mouseup", "mousemove", "mouseover", "mouseout",
    "mouseenter", "mouseleave"]);
  // The shell hands a bubbling event its target's ancestor chain and a non-bubbling one only its
  // target; the capture phase still visits a non-bubbling event's ancestors (a focus delegate
  // listens with capture on the form), so those come from the tree here.
  const visibilityEvent = () =>
    walk(new Ev("visibilitychange", { cancelable: false, bubbles: true, target: document }), [document, g]);
  const run = (type, init, chain, bubbles) => {
    const target = wrap(chain[0]);
    const Kind = type.startsWith("pointer") ? PointerEvent : type === "wheel" ? WheelEvent
      : MOUSE_TYPES.has(type) ? MouseEvent : Ev;
    const ev = new Kind(type, Object.assign({ bubbles, target }, init));
    let path = chain.map(wrap);
    if (bubbles) path.push(document, g);
    else if (path.length === 1) path = propagationPath(target);
    walk(ev, path, bubbles);
    return ev;
  };
  // --- observers ------------------------------------------------------------
  // The tree-changing natives are wrapped at the prelude method level, so every scripted
  // appendChild, removeChild, insertBefore, setAttribute, removeAttribute, textContent and
  // innerHTML change funnels through moRecord below before a microtask delivers the records.
  // bounded: disconnect() removes it; MEMORY_LIMIT (64 MiB) ends a page that only ever observes.
  const moObservers = new Set();
  // Who watches each node: node id -> the observing observers that registered on it. A change walks
  // the changed node's ancestors once and looks each up here, instead of each observer walking them.
  // Holds exactly the registrations of the observers in moObservers.
  // bounded: one entry per (observing observer, target) pair; disconnect() takes its pairs out.
  const moByTarget = new Map();
  let moOrder = 0;
  const moIndex = (o, id) => {
    let set = moByTarget.get(id);
    if (!set) moByTarget.set(id, (set = new Set()));
    set.add(o);
  };
  const moUnindex = (o, id) => {
    const set = moByTarget.get(id);
    if (!set) return;
    set.delete(o);
    if (!set.size) moByTarget.delete(id);
  };
  const moSchedule = (o) => {
    if (o.scheduled) return;
    o.scheduled = true;
    Promise.resolve().then(() => {
      o.scheduled = false;
      const records = o.pending.splice(0);
      if (!records.length) return;
      try { o.callback(records, o); } catch (e) { n.err("MutationObserver callback", errText(e)); }
    });
  };
  const moRecord = (type, id, extra) => {
    if (id == null || !moObservers.size) return;
    // Each observer takes its nearest registration: on the node itself any, on an ancestor only a
    // subtree one (a non-subtree observer only sees changes to the node itself).
    const found = new Map();
    for (let p = id; p != null; p = n.parent(p)) {
      const set = moByTarget.get(p);
      if (set) {
        for (const o of set) {
          if (found.has(o)) continue;
          const po = o.targets.get(p);
          if (p === id || po.subtree) found.set(o, po);
        }
      }
    }
    if (!found.size) return;
    // Records reach observers in the order they started observing, as the list kept them.
    const hits = Array.from(found.keys()).sort((a, b) => a.order - b.order);
    for (const o of hits) {
      const opt = found.get(o);
      const want = type === "attributes" ? opt.attributes
        : type === "characterData" ? opt.characterData : opt.childList;
      if (!want) continue;
      const rec = {
        type, target: wrap(id), addedNodes: [], removedNodes: [], attributeName: null,
      };
      Object.assign(rec, extra);
      o.pending.push(rec);
      moSchedule(o);
    }
  };
  g.MutationObserver = class MutationObserver {
    constructor(callback) {
      this.callback = callback;
      this.targets = new Map();
      this.pending = [];
      this.scheduled = false;
    }
    observe(target, options) {
      if (!target || target._id == null) return;
      this.targets.set(target._id, options || {});
      if (moObservers.has(this)) {
        moIndex(this, target._id);
        return;
      }
      // Observing again after disconnect() puts it last, as a push to the list did, with every target
      // it kept.
      moObservers.add(this);
      this.order = ++moOrder;
      for (const id of this.targets.keys()) moIndex(this, id);
    }
    disconnect() {
      if (!moObservers.delete(this)) return;
      for (const id of this.targets.keys()) moUnindex(this, id);
      // Records already queued before disconnect still deliver; later changes are ignored.
    }
    takeRecords() { return this.pending.splice(0); }
  };
  const moPatch = (proto, name, make) => {
    const orig = proto[name];
    proto[name] = function (...args) {
      const r = orig.apply(this, args);
      make(this, args);
      return r;
    };
  };
  // A custom element reaction follows the tree: an upgraded element inserted (or moved) into a
  // connected parent hears connectedCallback, one removed from a connected parent hears
  // disconnectedCallback. Only the subtree that moved is walked, never the document.
  moPatch(Element.prototype, "appendChild", (el, a) => {
    // A fragment's children are recorded one by one where they move (`adoptFragment`); the fragment
    // itself has no childList entry and is not a custom element.
    if (a[0] && a[0]._fragment) return;
    moRecord("childList", el._id, { addedNodes: [a[0]] });
    if (ce.size && el.isConnected) ceTree(a[0], "connectedCallback");
  });
  moPatch(Element.prototype, "insertBefore", (el, a) => {
    if (a[0] && a[0]._fragment) return;
    moRecord("childList", el._id, { addedNodes: [a[0]] });
    if (ce.size && el.isConnected) ceTree(a[0], "connectedCallback");
  });
  moPatch(Element.prototype, "removeChild", (el, a) => {
    moRecord("childList", el._id, { removedNodes: [a[0]] });
    // A parent still in the document after the removal means the removed child was in it too.
    if (ce.size && el.isConnected) ceTree(a[0], "disconnectedCallback");
  });
  moPatch(Element.prototype, "replaceChild", (el, a) => {
    // A fragment's arriving children were recorded by the move; a plain new child is added here. The
    // old child is always one removedNodes entry.
    const added = a[0] && a[0]._fragment ? [] : [a[0]];
    moRecord("childList", el._id, { addedNodes: added, removedNodes: [a[1]] });
    if (a[0] === a[1] || !ce.size || !el.isConnected) return; // replaceChild(c, c) replaces nothing
    ceTree(a[1], "disconnectedCallback");
    for (const k of added) ceTree(k, "connectedCallback");
  });
  // Custom element attribute reactions: an observed attribute (the class's list read once at define,
  // names lowercased) hears attributeChangedCallback(name, oldValue, newValue) once per change, with
  // `null` for an absent old or new value. The wrapper reads the old value before the native call and
  // the new one after it, on the same path as the MutationObserver record.
  const moAttr = (method, removing) => {
    const orig = Element.prototype[method];
    Element.prototype[method] = function (...args) {
      const name = String(args[0]);
      const key = name.toLowerCase();
      const ctor = ceClass.get(this);
      const observed = ctor && ceObserved.get(ctor);
      const heard = observed && observed.has(key);
      const oldValue = heard ? (n.getAttr(this._id, key) ?? null) : null;
      const r = orig.apply(this, args);
      moRecord("attributes", this._id, { attributeName: name });
      if (heard) {
        const newValue = removing ? null : (n.getAttr(this._id, key) ?? null);
        ceCall(this, "attributeChangedCallback", [key, oldValue, newValue]);
      }
      return r;
    };
  };
  moAttr("setAttribute", false);
  moAttr("removeAttribute", true);
  const moText = Object.getOwnPropertyDescriptor(Node.prototype, "textContent");
  Object.defineProperty(Node.prototype, "textContent", {
    configurable: true,
    get: moText.get,
    set(v) {
      moText.set.call(this, v);
      moRecord("characterData", this._id, {});
    },
  });
  const moHtml = Object.getOwnPropertyDescriptor(Element.prototype, "innerHTML");
  Object.defineProperty(Element.prototype, "innerHTML", {
    configurable: true,
    get: moHtml.get,
    set(v) {
      moHtml.set.call(this, v);
      moRecord("childList", this._id, {});
    },
  });

  g.IntersectionObserver = class IntersectionObserver {
    constructor(callback) {
      this.callback = callback;
      this.targets = new Set();
      this.pending = [];
    }
    observe(target) {
      if (!target || this.targets.has(target)) return;
      this.targets.add(target);
      // shortcut: no layout is read; the synthetic first record claims the element is visible.
      this.pending.push({ target, isIntersecting: true, intersectionRatio: 1 });
      Promise.resolve().then(() => {
        const records = this.pending.splice(0);
        if (!records.length) return;
        try { this.callback(records, this); } catch (e) { n.err("IntersectionObserver callback", errText(e)); }
      });
    }
    unobserve(target) { this.targets.delete(target); }
    disconnect() { this.targets.clear(); this.pending.length = 0; }
    takeRecords() { return this.pending.splice(0); }
  };

  g.ResizeObserver = class ResizeObserver {
    constructor(callback) {
      this.callback = callback;
      this.targets = new Set();
      this.pending = [];
    }
    // shortcut: no layout is read, so observing never schedules a callback by itself.
    observe(target) { if (target) this.targets.add(target); }
    unobserve(target) { this.targets.delete(target); }
    disconnect() { this.targets.clear(); this.pending.length = 0; }
    takeRecords() { return this.pending.splice(0); }
  };

  Object.defineProperty(g, "__meow", {
    value: {
      // D90: `window.matchMedia`'s lists hear a scheme flip here; the walk lives beside the lists.
      mediaSchemeChanged,
      // A throw the engine caught after JS unwound (a `<script>`'s): report it to the page, and say
      // whether a handler took it.
      error(init) {
        return handleError(
          String(init.message),
          init.source,
          init.line,
          init.col,
          null,
        );
      },
      // A socket thread's event, through `Js::poll_sockets`: the socket with this id hears it.
      wsEvent(e) {
        const ws = sockets.get(e.id);
        if (ws) ws._event(e);
      },
      fetchDone(init) {
        const p = FETCHES.get(init.id);
        if (!p) return;
        FETCHES.delete(init.id);
        if (init.error != null) p.reject(new TypeError(String(init.error)));
        else if (p.redirectError && init.redirected) {
          p.reject(new TypeError("fetch refused: the response was redirected and the request's redirect is error"));
        } else p.resolve(responseFromNetwork(init.status, new Headers(init.headers), init.body == null ? "" : String(init.body), String(init.url), !!init.redirected, init.bytes));
      },
      // Another tab's `localStorage` write: one non-bubbling `storage` event on the window per
      // changed key, with this document's URL and its `localStorage` as the event's area.
      // A dedicated worker's message or uncaught error, from `Js::poll_fetches`.
      workerEvent(init) {
        const w = WORKERS.get(init.id);
        if (!w) return;
        if (init.type === "message") {
          w.dispatchEvent(new MessageEvent("message", { data: JSON.parse(init.data).v, cancelable: false, ports: [] }));
        } else {
          w.dispatchEvent(new Ev("error", { message: String(init.data), filename: w._url, lineno: 0, colno: 0 }));
        }
      },
      // The worker thread is gone (it closed itself, or failed to load): its id is free.
      workerGone(id) { WORKERS.delete(id); },
      storageChanged(init) {
        for (let i = 0; i < init.keys.length; i += 1) {
          g.dispatchEvent(new StorageEvent("storage", {
            bubbles: false,
            key: String(init.keys[i]),
            oldValue: init.oldValue[i] == null ? null : String(init.oldValue[i]),
            newValue: init.newValue[i] == null ? null : String(init.newValue[i]),
            url: n.getHref(),
            storageArea: g.localStorage,
          }));
        }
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
        // The Rust side moves the stage before calling this, so a listener reads the new state. A
        // browser fires `readystatechange` at the document on every move, before `DOMContentLoaded`
        // and before `load`, and a page that branches on `readyState` and otherwise waits on this
        // event (the usual domready helper) needs it: without one it would wait forever.
        // (`document.readyState follows the page lifecycle`.)
        if (type === "DOMContentLoaded" || type === "load") {
          walk(new Ev("readystatechange", { cancelable: false, bubbles: false, target: document }), [document]);
        }
        if (type === "load") {
          // `<body onload=…>` is the window's load handler (P2-15). Every step below is a native call, and
          // a page whose budget is already spent throws from the first one. There is no budget left to
          // run a handler either, so skip the lookup quietly instead of logging a second budget error
          // for a page the script budget has already stopped.
          try {
            const b = n.query("body");
            const f = b == null ? null : attrHandler(wrap(b), "load");
            if (f) {
              try { f.call(g, ev); } catch (e) { reportError("onload attribute", errText(e), undefined, undefined, e); }
            }
          } catch (_) { /* budget spent: no onload runs */ }
        }
        // Leaving the page: `pagehide` at the window, then the page turns hidden — a `visibilitychange`
        // if it was on screen — before its `unload` listeners run.
        if (type === "unload") {
          walk(new Ev("pagehide", { cancelable: false, bubbles: false, target: document, persisted: false }), [g]);
          const wasVisible = !leaving && pageVisible;
          leaving = true;
          if (wasVisible) visibilityEvent();
        }
        walk(ev, type === "load" ? [g] : [document, g]);
        if (type === "load") {
          walk(new Ev("pageshow", { cancelable: false, bubbles: false, target: document, persisted: false }), [g]);
        }
      },
      // The shell switched tabs: this page's tab went on or off screen.
      visibilityChanged(visible) {
        const was = !leaving && pageVisible;
        pageVisible = !!visible;
        if (!leaving && was !== pageVisible) visibilityEvent();
      },
      // The viewport moved through the shell's own scroll (a key, `scroll_to`): one event at the
      // document and the window, with the new offset, and no ancestor walk — a browser fires the
      // page's scroll there (KNOWN_ISSUES had none at all, so lazy loading never woke).
      scrolled(y) {
        const ev = new Ev("scroll", { cancelable: false, bubbles: false, target: document, scrollX: 0, scrollY: y });
        walk(ev, [document, g]);
      },
      // The viewport's CSS size changed (the window, or the tab's zoom): one `resize` at the window,
      // which a browser fires there alone, not bubbling and not cancelable.
      resized() {
        walk(new Ev("resize", { cancelable: false, bubbles: false, target: g }), [g]);
      },
      tick(now) {
        let ran = 0;
        const began = n.now();
        const start = [];
        for (const t of timers.values()) if (t.due <= now) start.push(t);
        start.sort((a, b) => a.due - b.due || a.id - b.id);
        for (const t of start) {
          if (ran >= MAX) break;
          if (timers.get(t.id) !== t) continue; // cleared by an earlier callback
          if (t.every) t.due = Math.max(n.now(), now) + t.every;
          else clear(t.id);
          ran++;
          n.budget();
          if (t.idle) {
            const deadline = {
              didTimeout: t.timeoutAt != null && now >= t.timeoutAt,
              timeRemaining: () => Math.max(0, IDLE_SHARE - (n.now() - began)),
            };
            try { t.fn(deadline); } catch (e) { reportError("idle callback", errText(e), undefined, undefined, e); }
            continue;
          }
          try { t.fn(...t.args); } catch (e) { reportError("timer callback", errText(e), undefined, undefined, e); }
        }
        return ran;
      },
      next() {
        const t = earliest();
        return t ? t.due : null;
      },
    },
  });

  // --- AbortController / AbortSignal: a signal aborts once, with a reason (an AbortError DOMException unless
  // one is given), fires `abort` through `onabort` and its listeners, and `fetch` rejects with that reason.
  // `AbortSignal.timeout` is a timer from the list above, so it fires when the shell ticks.
  class DOMException extends Error {
    constructor(message, name) {
      super(message === undefined ? "" : String(message));
      this.name = name === undefined ? "Error" : String(name);
    }
  }
  g.DOMException = DOMException;
  const SIGNAL = Symbol("AbortSignal");
  class AbortSignal {
    constructor(key) {
      if (key !== SIGNAL) throw new TypeError("Illegal constructor");
      this._aborted = false;
      this._reason = undefined;
      this.onabort = null;
      this._l = {};
    }
    get aborted() { return this._aborted; }
    get reason() { return this._reason; }
    throwIfAborted() { if (this._aborted) throw this._reason; }
    _abort(reason) {
      if (this._aborted) return;
      this._aborted = true;
      this._reason = reason === undefined ? new DOMException("signal is aborted without reason", "AbortError") : reason;
      this.dispatchEvent(new Ev("abort", { cancelable: false, target: this }));
    }
    static abort(reason) {
      const s = new AbortSignal(SIGNAL);
      s._abort(reason);
      return s;
    }
    static timeout(ms) {
      const s = new AbortSignal(SIGNAL);
      addTimer(() => s._abort(new DOMException("signal timed out", "TimeoutError")), ms, false, []);
      return s;
    }
  }
  Object.assign(AbortSignal.prototype, ET);
  class AbortController {
    constructor() { this._signal = new AbortSignal(SIGNAL); }
    get signal() { return this._signal; }
    abort(reason) { this._signal._abort(reason); }
  }
  g.AbortSignal = AbortSignal;
  g.AbortController = AbortController;

  // --- history (KNOWN_ISSUES M6): `pushState`/`replaceState` keep this document's entries in the page and change
  // what `location` reports, with no navigation and no request; `back`/`forward`/`go` move only within those
  // entries and fire `popstate` on window. Leaving the document stays the shell's (Alt+Left), so the list starts
  // at the loaded page. shortcut: only `location` sees a pushed URL; `document.URL`, relative fetches and links
  // still resolve against the loaded address, and a state is kept as is, not cloned. Upgrade by telling the
  // shell about a same-document URL change.
  if (typeof g.DOMException !== "function") {
    g.DOMException = class DOMException extends Error {
      constructor(message, name) {
        super(message === undefined ? "" : String(message));
        this.name = name === undefined ? "Error" : String(name);
      }
    };
  }
  const securityError = (message) => {
    const e = new g.DOMException(message, "SecurityError");
    Object.defineProperty(e, "code", { value: 18, configurable: true });
    return e;
  };
  // The entry URL for `url`: the current one when absent, else resolved against it and of the same origin.
  const entryHref = (url) => {
    if (url === undefined || url === null) return hrefNow();
    let parts;
    try { parts = n.urlParts(String(url), hrefNow()); } catch (e) { throw securityError("invalid URL"); }
    const now = partsNow();
    if (parts[8] !== now[8] || parts[1] !== now[1]) {
      throw securityError("a history entry must keep the document's origin");
    }
    // A `file:` or `data:` document's origin serialises as "null" for every URL, so the origin check
    // above lets it push a different path. The HTML spec refuses anything but a change of query or
    // fragment for a document whose scheme is not http(s) (69af6e6 review, after-promotion 1). Its own
    // path is `url_parts[5]`; the pushed URL is `parts[0]`, so a refusal changes nothing.
    if (parts[1] !== "http:" && parts[1] !== "https:" && parts[5] !== now[5]) {
      throw securityError("a non-http(s) document can only change its query or fragment");
    }
    return parts[0];
  };
  const history = {
    scrollRestoration: "auto",
    get length() { return histEntries.length; },
    get state() { return histEntries[histAt].state; },
    pushState(state, title, url) {
      const href = entryHref(url);
      histEntries.splice(histAt + 1);
      histEntries.push({ state: state === undefined ? null : state, href });
      histAt = histEntries.length - 1;
      // Past the cap the oldest entry goes, one shift per push, and `histAt` moves with it so it still
      // names the same entry.
      if (histEntries.length > HISTORY_MAX) {
        histEntries.shift();
        histAt -= 1;
      }
    },
    replaceState(state, title, url) {
      const href = entryHref(url);
      histEntries[histAt] = { state: state === undefined ? null : state, href };
    },
    // Async like a browser's traversal: `popstate` fires after the calling script, with the entry's state.
    go(delta) {
      const to = histAt + (Math.trunc(Number(delta)) || 0);
      if (to === histAt || to < 0 || to >= histEntries.length) return;
      const oldURL = histEntries[histAt].href ?? n.getHref();
      const newURL = histEntries[to].href ?? n.getHref();
      histAt = to;
      const state = histEntries[to].state;
      Promise.resolve().then(() => {
        walk(new Ev("popstate", { cancelable: false, state, target: g }), [g]);
        // A traversal that changes the fragment fires `hashchange` in the same step, after
        // `popstate`; one that only changes the state fires none.
        if (fragmentOf(oldURL) !== fragmentOf(newURL)) {
          walk(hashChange(oldURL, newURL), [g]);
        }
      });
    },
    back() { history.go(-1); },
    forward() { history.go(1); },
  };
  g.history = history;

  // --- base64 and crypto (alpha item 8): a bundle that decodes a token (`atob`) or makes a nonce
  // (`crypto.getRandomValues`) otherwise throws. `btoa`/`atob` are Latin-1 over code units 0..255 and
  // throw an `InvalidCharacterError` on a bad string; `atob` ignores ASCII whitespace, as the spec says.
  const B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  const invalidChar = (msg) => new DOMException(msg, "InvalidCharacterError");
  const btoa = (data) => {
    const s = String(data);
    let out = "";
    for (let i = 0; i < s.length; i += 3) {
      const a = s.charCodeAt(i);
      const b = i + 1 < s.length ? s.charCodeAt(i + 1) : 0;
      const c = i + 2 < s.length ? s.charCodeAt(i + 2) : 0;
      if (a > 255 || b > 255 || c > 255) throw invalidChar("btoa: the string contains a character outside Latin-1");
      const n = (a << 16) | (b << 8) | c;
      out += B64[(n >> 18) & 63] + B64[(n >> 12) & 63] +
        (i + 1 < s.length ? B64[(n >> 6) & 63] : "=") +
        (i + 2 < s.length ? B64[n & 63] : "=");
    }
    return out;
  };
  g.btoa = btoa;
  g.atob = (data) => {
    // Forgiving-base64: strip ASCII whitespace, then reject any character outside the alphabet or a
    // trailing pad, and a length no whole group of four can stand for.
    let s = String(data).replace(/[\t\n\f\r ]/g, "");
    if (!/^[A-Za-z0-9+/]*={0,2}$/.test(s)) throw invalidChar("atob: the string is not valid base64");
    s = s.replace(/=+$/, "");
    if (s.length % 4 === 1) throw invalidChar("atob: the string is not valid base64");
    let bits = 0, acc = 0, out = "";
    for (let i = 0; i < s.length; i++) {
      acc = (acc << 6) | B64.indexOf(s[i]);
      bits += 6;
      if (bits >= 8) {
        bits -= 8;
        out += String.fromCharCode((acc >> bits) & 0xff);
      }
    }
    return out;
  };

  // `crypto.getRandomValues` fills the bytes of any integer typed array from the one `/dev/urandom`
  // native; `crypto.randomUUID` builds a v4 UUID from sixteen of them. The native refuses more than
  // 65536 bytes a call with a `QuotaExceededError`, as the Web Crypto spec says.
  g.crypto = {
    getRandomValues(array) {
      if (!ArrayBuffer.isView(array)) throw new TypeError("crypto.getRandomValues: the argument is not an integer typed array");
      const bytes = new Uint8Array(array.buffer, array.byteOffset, array.byteLength);
      bytes.set(n.random(bytes.length));
      return array;
    },
    randomUUID() {
      const b = n.random(16);
      b[6] = (b[6] & 0x0f) | 0x40;               // version 4
      b[8] = (b[8] & 0x3f) | 0x80;               // variant 1
      const hex = b.map((x) => x.toString(16).padStart(2, "0")).join("");
      return hex.slice(0, 8) + "-" + hex.slice(8, 12) + "-" + hex.slice(12, 16) + "-" +
        hex.slice(16, 20) + "-" + hex.slice(20);
    },
  };

  // Digest and raw HMAC share the native SHA implementation.
  const subtleBytes = (data) => {
    if (data instanceof ArrayBuffer) return new Uint8Array(data);
    if (ArrayBuffer.isView(data)) return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
    throw new TypeError("crypto.subtle: the data is not a BufferSource");
  };
  const algorithmName = (algorithm) =>
    String(typeof algorithm === "object" && algorithm !== null ? algorithm.name : algorithm).toUpperCase();
  const hashName = (algorithm) => {
    const name = algorithmName(algorithm);
    if (!["SHA-1", "SHA-256", "SHA-384", "SHA-512"].includes(name)) {
      throw new DOMException("Unrecognized algorithm name", "NotSupportedError");
    }
    return name;
  };
  const sha = (name, bytes) => n.digest(name, Array.from(bytes));
  const CRYPTO_KEY_TOKEN = {};
  class CryptoKey {
    constructor(token, extractable, usages, hash, length) {
      if (token !== CRYPTO_KEY_TOKEN) throw new TypeError("Illegal constructor");
      Object.defineProperties(this, {
        type: { value: "secret", enumerable: true },
        extractable: { value: !!extractable, enumerable: true },
        usages: { value: Object.freeze(usages), enumerable: true },
        algorithm: {
          value: Object.freeze({ name: "HMAC", hash: Object.freeze({ name: hash }), length }),
          enumerable: true,
        },
      });
      Object.freeze(this);
    }
  }
  g.CryptoKey = CryptoKey;
  const hmacKeys = new WeakMap(); // One padded block per live key, on the page's heap.
  const hmac = (algorithm, key, data, usage) => {
    if (algorithmName(algorithm) !== "HMAC") {
      throw new DOMException("Unrecognized algorithm name", "NotSupportedError");
    }
    const block = hmacKeys.get(key);
    if (!block) throw new TypeError("Expected an HMAC key");
    if (!key.usages.includes(usage)) throw new DOMException("Invalid key usage", "InvalidAccessError");
    const hash = key.algorithm.hash.name;
    const bytes = subtleBytes(data);
    const inner = new Uint8Array(block.length + bytes.length);
    for (let i = 0; i < block.length; i++) inner[i] = block[i] ^ 0x36;
    inner.set(bytes, block.length);
    const outer = Array.from(block, x => x ^ 0x5c);
    return new Uint8Array(n.digest(hash, outer.concat(sha(hash, inner))));
  };
  const subtle = {
    async digest(algorithm, data) {
      return new Uint8Array(sha(hashName(algorithm), subtleBytes(data))).buffer;
    },
    async importKey(format, data, algorithm, extractable, usages) {
      if (typeof algorithm === "string") throw new TypeError("Expected key import parameters");
      if (format !== "raw" || algorithmName(algorithm) !== "HMAC") {
        throw new DOMException("Unsupported key format or algorithm", "NotSupportedError");
      }
      const hashAlgorithm = algorithm.hash;
      if (hashAlgorithm == null || (typeof hashAlgorithm === "object" && hashAlgorithm.name === undefined)) {
        throw new TypeError("Expected a hash algorithm");
      }
      const hash = hashName(hashAlgorithm);
      const uses = [];
      for (const usage of usages) {
        if (usage !== "sign" && usage !== "verify") {
          throw new DOMException("Invalid HMAC key usage", "SyntaxError");
        }
        if (!uses.includes(usage)) uses.push(usage);
      }
      if (!uses.length) throw new DOMException("Missing HMAC key usages", "SyntaxError");
      const bytes = subtleBytes(data);
      const bitLength = bytes.length * 8;
      const requestedLength = algorithm.length;
      if (!bitLength || (requestedLength !== undefined && Number(requestedLength) !== bitLength)) {
        throw new DOMException("Invalid HMAC key length", "DataError");
      }
      const block = new Uint8Array(hash === "SHA-384" || hash === "SHA-512" ? 128 : 64);
      block.set(bytes.length > block.length ? sha(hash, bytes) : bytes);
      const key = new CryptoKey(CRYPTO_KEY_TOKEN, extractable, uses, hash, bitLength);
      hmacKeys.set(key, block);
      return key;
    },
    async sign(algorithm, key, data) {
      return hmac(algorithm, key, data, "sign").buffer;
    },
    async verify(algorithm, key, signature, data) {
      const mac = hmac(algorithm, key, data, "verify");
      const tag = subtleBytes(signature);
      // Always compare the full digest, even for a truncated tag.
      let diff = mac.length ^ tag.length;
      for (let i = 0; i < mac.length; i++) diff |= mac[i] ^ tag[i];
      return diff === 0;
    },
  };
  for (const m of ["encrypt", "decrypt", "generateKey", "deriveKey", "deriveBits",
    "exportKey", "wrapKey", "unwrapKey"]) {
    subtle[m] = () => Promise.reject(new DOMException("crypto.subtle." + m + " is not supported", "NotSupportedError"));
  }
  Object.defineProperty(g.crypto, "subtle", {
    get: () => (g.isSecureContext ? subtle : undefined),
    enumerable: true,
    configurable: true,
  });

  // Alpha item 8: CustomEvent and window.postMessage.
  class CustomEvent extends Ev {
    constructor(type, init = {}) {
      super(type, init);
      if (init.detail === undefined) this.detail = null;
    }
    // What spf.js (GitHub issue 8) calls on a `createEvent("CustomEvent")` result.
    initCustomEvent(type, bubbles, cancelable, detail) {
      this.initEvent(type, bubbles, cancelable);
      this.detail = detail === undefined ? null : detail;
    }
  }
  g.CustomEvent = CustomEvent;

  class MessageEvent extends Ev {
    constructor(type, init = {}) {
      super(type, init);
      this.data = init.data === undefined ? null : init.data;
      this.origin = init.origin === undefined ? "" : init.origin;
      this.source = init.source === undefined ? null : init.source;
    }
  }
  g.MessageEvent = MessageEvent;
  // `window.open`: `_self`, `_top` and `_parent` navigate this page; any other target is a new
  // background tab, which the user's own click or key press must be under way for (one per press).
  // No handle to the opened page comes back, so the answer is `null`, as for a blocked popup; an
  // empty URL (an `about:blank` popup a script would then write into) opens nothing.
  g.open = (url, target) => {
    const href = url === undefined || url === null ? "" : String(url);
    if (href === "") return null;
    const t = target === undefined || target === null ? "_blank" : String(target).toLowerCase();
    if (t === "_self" || t === "_top" || t === "_parent") {
      n.navigate(href, false);
      return g;
    }
    n.openTab(href);
    return null;
  };
  // --- WebSocket ---------------------------------------------------------------
  // The socket runs on a thread of its own (the engine's `wsOpen`); its events arrive through
  // `__meow.wsEvent` from the event loop's poller. A failure tells the page only that the connection
  // failed, as a browser's does.
  class CloseEvent extends Ev {
    constructor(type, init = {}) {
      super(type, init);
      this.code = init.code ?? 0;
      this.reason = init.reason == null ? "" : String(init.reason);
      this.wasClean = !!init.wasClean;
    }
  }
  g.CloseEvent = CloseEvent;
  // bounded: a socket leaves when its close arrives; the engine caps open sockets at sixteen.
  const sockets = new Map();
  let nextSocket = 1;
  const TOKEN_CHARS = /^[!#$%&'*+\-.^_`|~0-9A-Za-z]+$/;
  class WebSocket extends EventTarget {
    constructor(url, protocols) {
      super();
      let u;
      try { u = new URL(String(url), n.getHref()); } catch (_) {
        throw new DOMException("The URL '" + url + "' is invalid.", "SyntaxError");
      }
      if (u.protocol === "http:") u.protocol = "ws:";
      else if (u.protocol === "https:") u.protocol = "wss:";
      if (u.protocol !== "ws:" && u.protocol !== "wss:") {
        throw new DOMException("The URL's scheme must be either 'ws' or 'wss'.", "SyntaxError");
      }
      if (u.hash) throw new DOMException("The URL contains a fragment identifier.", "SyntaxError");
      const list = protocols === undefined ? [] : typeof protocols === "string" ? [protocols] : Array.from(protocols, String);
      if (new Set(list).size !== list.length || list.some((p) => !TOKEN_CHARS.test(p))) {
        throw new DOMException("The subprotocol list is invalid.", "SyntaxError");
      }
      const page = new URL(n.getHref());
      if (page.protocol === "https:" && u.protocol === "ws:") {
        throw new DOMException("An insecure WebSocket connection may not be initiated from a page loaded over HTTPS.", "SecurityError");
      }
      this._url = u.href;
      this._state = 0;
      this._protocol = "";
      this._binaryType = "blob";
      this._id = nextSocket++;
      sockets.set(this._id, this);
      const refused = n.wsOpen(this._id, this._url, list);
      if (refused != null) {
        // Refused before anything left: the page hears the failure on a later turn, as for a
        // connection that failed.
        setTimeout(() => {
          this._event({ kind: "error" });
          this._event({ kind: "close", code: 1006, reason: "", clean: false });
        }, 0);
      }
    }
    get url() { return this._url; }
    get readyState() { return this._state; }
    get protocol() { return this._protocol; }
    get extensions() { return ""; }
    get bufferedAmount() { return this._state === 1 ? n.wsBuffered(this._id) : 0; }
    get binaryType() { return this._binaryType; }
    set binaryType(v) { if (v === "blob" || v === "arraybuffer") this._binaryType = v; }
    send(data) {
      if (this._state === 0) throw new DOMException("Still in CONNECTING state.", "InvalidStateError");
      if (this._state !== 1) return;
      let sent;
      if (typeof data === "string") sent = n.wsSend(this._id, data, null);
      else if (data instanceof ArrayBuffer) sent = n.wsSend(this._id, null, Array.from(new Uint8Array(data)));
      else if (ArrayBuffer.isView(data)) {
        sent = n.wsSend(this._id, null, Array.from(new Uint8Array(data.buffer, data.byteOffset, data.byteLength)));
      } else if (data instanceof Blob) sent = n.wsSend(this._id, null, Array.from(blobOf(data)));
      else sent = n.wsSend(this._id, String(data), null);
      // The engine's send buffer was full: the socket is failed and gone, and the page hears an error
      // and an unclean close on a later turn, as for a connection that broke.
      if (sent === -1) {
        this._state = 2;
        setTimeout(() => {
          this._event({ kind: "error" });
          this._event({ kind: "close", code: 1006, reason: "", clean: false });
        }, 0);
      }
    }
    close(code, reason) {
      if (code !== undefined && code !== 1000 && !(code >= 3000 && code <= 4999)) {
        throw new DOMException("The close code must be either 1000, or between 3000 and 4999.", "InvalidAccessError");
      }
      const why = reason === undefined ? "" : String(reason);
      if (new TextEncoder().encode(why).length > 123) {
        throw new DOMException("The close reason must not be greater than 123 UTF-8 bytes.", "SyntaxError");
      }
      if (this._state >= 2) return;
      this._state = 2;
      n.wsClose(this._id, code ?? 1000, why);
    }
    _event(e) {
      if (e.kind === "open") {
        if (this._state === 0) this._state = 1;
        this._protocol = e.protocol || "";
        this.dispatchEvent(new Ev("open", { cancelable: false, target: this }));
      } else if (e.kind === "message") {
        if (this._state !== 1) return;
        const data = e.bytes !== undefined
          ? (this._binaryType === "arraybuffer" ? e.bytes : new Blob([new Uint8Array(e.bytes)]))
          : e.data;
        const u = new URL(this._url);
        const origin = u.protocol + "//" + u.host;
        this.dispatchEvent(new MessageEvent("message", { cancelable: false, target: this, data, origin }));
      } else if (e.kind === "error") {
        this._state = 3;
        this.dispatchEvent(new Ev("error", { cancelable: false, target: this }));
      } else if (e.kind === "close") {
        this._state = 3;
        sockets.delete(this._id);
        this.dispatchEvent(new CloseEvent("close", { cancelable: false, target: this, code: e.code, reason: e.reason, wasClean: e.clean }));
      }
    }
  }
  Object.assign(WebSocket, { CONNECTING: 0, OPEN: 1, CLOSING: 2, CLOSED: 3 });
  Object.assign(WebSocket.prototype, { CONNECTING: 0, OPEN: 1, CLOSING: 2, CLOSED: 3 });
  g.WebSocket = WebSocket;
  // The second argument says which window is meant: `*` any, `/` (the default, and a missing argument)
  // this caller's own origin, and anything else its origin — the spec reduces a targetOrigin to that, so
  // a path or a trailing slash is not a reason to drop a message, and an options object's
  // `targetOrigin` is read the same way (057def0 review 1).
  g.postMessage = (data, targetOrigin = "/") => {
    const origin = partsNow()[8];
    if (typeof targetOrigin === "object" && targetOrigin) {
      targetOrigin = targetOrigin.targetOrigin === undefined ? "/" : targetOrigin.targetOrigin;
    }
    if (targetOrigin === "/") targetOrigin = origin;
    else if (targetOrigin !== "*") targetOrigin = n.urlParts(String(targetOrigin), "")[8];
    if (targetOrigin !== "*" && targetOrigin !== origin) return;
    const ev = new MessageEvent("message", {
      data,
      origin,
      source: g,
      ports: [],
      cancelable: false,
    });
    addTimer(() => g.dispatchEvent(ev), 0, false, []);
  };

  // GitHub issue 8: `MessageChannel`. The two ports are entangled; `postMessage` hands the data to the
  // other port and schedules one later task per message on the same timer list `window.postMessage`
  // uses, so nothing runs inside the script that posted it and the post order survives. A port that has
  // not started holds its messages until `start()` or an `onmessage` handler arrives — an
  // `addEventListener` alone is a listener, not a start — and `close()` stops delivery.
  // shortcut: the data is passed unserialised, as `window.postMessage` does here, and the optional
  // transfer list is not implemented.
  class MessagePort {
    constructor() {
      this._peer = null;
      this._queue = [];
      this._started = false;
      this._closed = false;
      this._h = null;
      // The dispatcher reads an `on<type>` handler from the target's own property, so the handler is an
      // own accessor and its setter is the start the spec's `onmessage` performs.
      Object.defineProperty(this, "onmessage", {
        configurable: true,
        enumerable: true,
        get() { return this._h; },
        set(f) {
          this._h = typeof f === "function" ? f : null;
          if (this._h) this.start();
        },
      });
    }
    addEventListener(t, f, o) { ET.addEventListener.call(this, t, f, o); }
    removeEventListener(t, f, o) { ET.removeEventListener.call(this, t, f, o); }
    dispatchEvent(ev) { return ET.dispatchEvent.call(this, ev); }
    start() {
      if (this._started || this._closed) return;
      this._started = true;
      const queued = this._queue;
      this._queue = [];
      for (const ev of queued) addTimer(() => this._deliver(ev), 0, false, []);
    }
    close() {
      this._closed = true;
      this._queue = [];
      this._h = null;
    }
    postMessage(data) {
      const to = this._peer;
      if (this._closed || !to || to._closed) return;
      // `ports` is the spec's empty sequence: a page that reads `e.ports.length` gets 0, not a throw.
      const ev = new MessageEvent("message", { data, cancelable: false, ports: [] });
      if (!to._started) to._queue.push(ev);
      else addTimer(() => to._deliver(ev), 0, false, []);
    }
    _deliver(ev) { if (!this._closed) this.dispatchEvent(ev); }
  }
  g.MessagePort = MessagePort;
  class MessageChannel {
    constructor() {
      this.port1 = new MessagePort();
      this.port2 = new MessagePort();
      this.port1._peer = this.port2;
      this.port2._peer = this.port1;
    }
  }
  g.MessageChannel = MessageChannel;

  // Dedicated workers (D374): the script runs on a thread of its own with no DOM, and a message is
  // copied as JSON text, so only what JSON keeps survives. The URL must be the page's own origin, as
  // a browser requires. `type: "module"` and `SharedWorker` are not implemented.
  // An entry leaves on terminate or when the worker's thread ends.
  // bounded: the native's MAX_WORKERS (8), refused past.
  const WORKERS = new Map();
  let workerSeq = 0;
  class Worker extends EventTarget {
    constructor(url, options) {
      super();
      if (options && options.type === "module") {
        throw new DOMException("module workers are not supported yet", "NotSupportedError");
      }
      const target = resolveFetchUrl(url);
      const id = ++workerSeq;
      const refused = n.workerStart(id, target);
      if (refused != null) throw new DOMException(String(refused[1]), String(refused[0]));
      this._id = id;
      this._url = target;
      this.onmessage = this.onerror = null;
      WORKERS.set(id, this);
    }
    postMessage(data) {
      if (!WORKERS.has(this._id)) return;
      const json = JSON.stringify({ v: data });
      const refused = n.workerPost(this._id, json);
      if (refused != null) throw new DOMException(String(refused[1]), String(refused[0]));
    }
    terminate() {
      WORKERS.delete(this._id);
      n.workerTerminate(this._id);
    }
  }
  g.Worker = Worker;

  // Alpha item 8: the legacy dialog calls a page still makes in a submit handler or before a
  // destructive action. This shell draws no dialogs — there is no user here to ask — so each answers
  // with the safe value and the rest of the handler runs: `confirm` says no, `prompt` says nothing was
  // entered. shortcut: a real modal and the user's answer when the window grows one (the `<dialog>`
  // task waits on the same thing); the argument is stringified so an object reaches the stub instead
  // of throwing inside it, and nothing is written to stderr.
  g.alert = (message) => { String(message); };
  g.confirm = (message) => { String(message); return false; };
  g.prompt = (message, fallback = "") => { String(message); String(fallback); return null; };

  // Alpha item 8: `DOMParser` for the template libraries and sanitizers that parse a fragment before
  // inserting it. shortcut: this is not a full Document — one detached element holds the parsed
  // nodes, only `text/html` is supported, and there is no head/body split or live document. The
  // markup takes the same detached `innerHTML` path as any created element, so its `<script>`
  // elements never run and the depth and node budgets of that path bound it.
  g.DOMParser = class DOMParser {
    parseFromString(markup, type) {
      if (String(type).toLowerCase() !== "text/html") {
        throw new TypeError("DOMParser only supports text/html");
      }
      const root = document.createElement("div");
      root.innerHTML = markup;
      const byId = (id) => root.querySelectorAll("[id]")
        .find((el) => n.getAttr(el._id, "id") === String(id)) ?? null;
      return {
        body: root,
        documentElement: root,
        querySelector: (s) => root.querySelector(s),
        querySelectorAll: (s) => root.querySelectorAll(s),
        getElementById: byId,
        get title() {
          const title = root.querySelector("title");
          return title ? title.textContent : "";
        },
      };
    }
  };

  // `TextEncoder`, `TextDecoder`, `structuredClone` and `FormData`: globals sites assume, so a bundle
  // that touches one no longer throws and loses the rest of its script. Ported from the unmerged
  // `lith/js-encoding` change; its `requestIdleCallback` is not here because this tree has its own.
  const dce = (msg) => {
    const e = new Error(msg);
    e.name = "DataCloneError";
    e.code = 25;
    return e;
  };
  const toBytes = (input) => {
    if (input === undefined) return new Uint8Array(0);
    if (input instanceof ArrayBuffer) return new Uint8Array(input);
    if (ArrayBuffer.isView(input)) return new Uint8Array(input.buffer, input.byteOffset, input.byteLength);
    throw new TypeError("the input is not an ArrayBuffer or a view");
  };
  class TextEncoder {
    get encoding() { return "utf-8"; }
    encode(str) {
      str = String(str === undefined ? "" : str);
      const out = [];
      for (let i = 0; i < str.length; i++) {
        let c = str.charCodeAt(i);
        if (c >= 0xd800 && c <= 0xdbff && i + 1 < str.length) {
          const d = str.charCodeAt(i + 1);
          if (d >= 0xdc00 && d <= 0xdfff) { c = 0x10000 + ((c - 0xd800) << 10) + (d - 0xdc00); i++; }
        }
        if (c >= 0xd800 && c <= 0xdfff) c = 0xfffd; // a lone surrogate
        if (c < 0x80) out.push(c);
        else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 63));
        else if (c < 0x10000) out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
        else out.push(0xf0 | (c >> 18), 0x80 | ((c >> 12) & 63), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
      }
      return Uint8Array.from(out);
    }
  }
  class TextDecoder {
    constructor(label, options) {
      const l = String(label === undefined ? "utf-8" : label).trim().toLowerCase();
      if (l !== "utf-8" && l !== "utf8" && l !== "unicode-1-1-utf-8") {
        throw new RangeError("the encoding label " + l + " is not supported (utf-8 only)");
      }
      this._fatal = !!(options && options.fatal);
      this._bom = !!(options && options.ignoreBOM);
      // The unfinished UTF-8 sequence held between `decode(…, { stream: true })` calls.
      this._tail = null;
      // Whether this stream has already passed its start (where a BOM may be stripped).
      this._bomDone = false;
    }
    get encoding() { return "utf-8"; }
    get fatal() { return this._fatal; }
    get ignoreBOM() { return this._bom; }
    decode(input, options) {
      const more = !!(options && options.stream);
      let b = toBytes(input);
      if (this._tail) {
        const joined = new Uint8Array(this._tail.length + b.length);
        joined.set(this._tail);
        joined.set(b, this._tail.length);
        b = joined;
        this._tail = null;
      }
      let out = "";
      let i = 0;
      if (!this._bom && !this._bomDone && b.length >= 3 && b[0] === 0xef && b[1] === 0xbb && b[2] === 0xbf) i = 3;
      const bad = () => {
        if (this._fatal) throw new TypeError("the bytes are not valid utf-8");
        out += "\ufffd";
      };
      while (i < b.length) {
        const c = b[i];
        let need = 0, cp = 0, min = 0;
        if (c < 0x80) { out += String.fromCharCode(c); i++; continue; }
        if (c >= 0xc2 && c <= 0xdf) { need = 1; cp = c & 0x1f; min = 0x80; }
        else if (c >= 0xe0 && c <= 0xef) { need = 2; cp = c & 0x0f; min = 0x800; }
        else if (c >= 0xf0 && c <= 0xf4) { need = 3; cp = c & 0x07; min = 0x10000; }
        else { bad(); i++; continue; }
        // The second byte has its own range: E0 needs A0–BF, ED 80–9F, F0 90–BF and F4 80–8F. A byte
        // outside it is one malformed byte (one replacement), and the bytes after it are read again as
        // their own, which is the spec's maximal-subpart rule.
        const second = b[i + 1];
        if (second === undefined) {
          if (more) { this._tail = b.slice(i); break; }
          bad();
          i++;
          continue;
        }
        const secondOk =
          (c !== 0xe0 || (second >= 0xa0 && second <= 0xbf)) &&
          (c !== 0xed || (second >= 0x80 && second <= 0x9f)) &&
          (c !== 0xf0 || (second >= 0x90 && second <= 0xbf)) &&
          (c !== 0xf4 || (second >= 0x80 && second <= 0x8f));
        if (!secondOk) { bad(); i++; continue; }
        let j = 1;
        for (; j <= need; j++) {
          const d = b[i + j];
          if (d === undefined || (d & 0xc0) !== 0x80) break;
          cp = (cp << 6) | (d & 0x3f);
        }
        // A sequence cut off by the end of this chunk is held, not replaced, while the stream goes on.
        if (j <= need && b[i + j] === undefined && more) {
          this._tail = b.slice(i);
          break;
        }
        if (j <= need || cp < min || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff)) {
          bad();
          i += Math.max(j, 1); // the maximal valid prefix is one replacement
          continue;
        }
        out += String.fromCodePoint(cp);
        i += need + 1;
      }
      // The stream has passed its start once a chunk left no tail behind, once a byte before the tail
      // was decoded (the tail is shorter than the chunk), or once three bytes arrived — an unfinished
      // sequence that a BOM could still turn into is at most two bytes. A non-stream call ends the
      // stream, so a later one strips a BOM again.
      if (b.length > 0 && (this._tail === null || this._tail.length < b.length || b.length >= 3)) {
        this._bomDone = true;
      }
      if (!more) this._bomDone = false;
      return out;
    }
  }
  g.TextEncoder = TextEncoder;
  g.TextDecoder = TextDecoder;
  // `Blob`, `File` and `FileReader`: a page that builds a download (`new Blob([...], { type })`), reads
  // a constructed file, or calls `response.blob()` threw before and the rest of its script stopped. A
  // Blob's bytes are one Uint8Array copied from its parts at construction — a string as UTF-8, an
  // ArrayBuffer or a view of one byte for byte — capped at the text natives' 1 MiB per blob but not
  // charged to the document's text budget: they are JS heap, bounded by the runtime's heap limit, and
  // the budget only counts up, so charging would spend it for every later text write.
  const blobPartBytes = (part) => {
    if (part instanceof Blob) return blobOf(part);
    if (typeof part === "string") {
      // UTF-8 is never shorter than the JS string: a part already over the cap in characters cannot
      // come back under it, so refuse before the encode spends the script's 2 s budget on bytes that
      // are thrown away.
      n.blobBytes(part.length);
      return new TextEncoder().encode(part);
    }
    if (part instanceof ArrayBuffer) return new Uint8Array(part.slice(0));
    if (ArrayBuffer.isView(part)) {
      return new Uint8Array(part.buffer.slice(part.byteOffset, part.byteOffset + part.byteLength));
    }
    throw new TypeError("a Blob part is not a string, an ArrayBuffer or a view");
  };
  // A Blob's bytes, kept where the page cannot reach them: a page-writable `_bytes` let a page swap
  // in any array it liked after the constructor's 1 MiB check, and every reader trusted it.
  const BLOB_BYTES = new WeakMap();
  const blobOf = (blob) => BLOB_BYTES.get(blob);
  const blobBytes = (parts) => {
    const pieces = [];
    let total = 0;
    if (parts !== undefined && parts !== null) {
      for (const part of parts) {
        const bytes = blobPartBytes(part);
        total += bytes.length;
        pieces.push(bytes);
      }
    }
    // Past the cap the native throws the text natives' RangeError before anything is kept.
    n.blobBytes(total);
    const all = new Uint8Array(total);
    let at = 0;
    for (const bytes of pieces) {
      all.set(bytes, at);
      at += bytes.length;
    }
    return all;
  };
  // A Blob's type is printable ASCII only: a type with a character outside U+0020..U+007E (a line
  // break, say) is the empty string, as the File API says, so it can never reach a multipart part's
  // `Content-Type` header and break that part's framing.
  const blobType = (type) => {
    if (type === undefined) return "";
    const text = String(type);
    return /^[\x20-\x7e]*$/.test(text) ? text.toLowerCase() : "";
  };
  // `ToIntegerOrInfinity` as `slice` reads it: unparsable is 0, the rest is truncated (and ±Infinity
  // clamps later, against the blob's own size).
  const blobIndex = (v) => {
    const number = Number(v);
    return Number.isNaN(number) ? 0 : Math.trunc(number);
  };
  class Blob {
    constructor(parts, options) {
      BLOB_BYTES.set(this, blobBytes(parts));
      this._type = blobType(options && options.type);
    }
    get size() { return blobOf(this).length; }
    get type() { return this._type; }
    text() { return Promise.resolve(new TextDecoder().decode(blobOf(this))); }
    arrayBuffer() { return Promise.resolve(blobOf(this).slice().buffer); }
    slice(start, end, type) {
      const size = blobOf(this).length;
      let from = blobIndex(start);
      let to = end === undefined ? size : blobIndex(end);
      from = from < 0 ? Math.max(size + from, 0) : Math.min(from, size);
      to = to < 0 ? Math.max(size + to, 0) : Math.min(to, size);
      return new Blob([blobOf(this).subarray(from, Math.max(to, from))], { type: type });
    }
  }
  class File extends Blob {
    constructor(parts, name, options) {
      super(parts, options);
      this._name = String(name);
      this._lastModified = options && options.lastModified !== undefined
        ? Number(options.lastModified)
        : Date.now();
    }
    get name() { return this._name; }
    get lastModified() { return this._lastModified; }
  }
  class FileReader {
    constructor() {
      this.result = null;
      this.error = null;
      this.readyState = 0;
      this.onload = null;
      this.onerror = null;
    }
    _fire(type) {
      const on = this["on" + type];
      if (typeof on !== "function") return;
      try { on.call(this, { type: type, target: this }); } catch (e) { n.err("FileReader " + type + " handler", errText(e)); }
    }
    _read(blob, convert) {
      // The conversion runs in a timer, under the script budget, whose interrupt no `catch` sees: a
      // conversion that started and never ended was cut off, and its read is over. Without this the
      // reader stayed mid-read for good and every later read threw.
      if (this.readyState === 1 && this._converting) {
        this._converting = false;
        this.readyState = 2;
        this.error = new DOMException("the read was interrupted", "AbortError");
      }
      if (this.readyState === 1) throw new DOMException("a read is already in progress", "InvalidStateError");
      if (!(blob instanceof Blob)) throw new TypeError("FileReader needs a Blob");
      this.result = null;
      this.error = null;
      this.readyState = 1;
      addTimer(() => {
        this._converting = true;
        let result;
        try {
          result = convert(blob);
        } catch (e) {
          this._converting = false;
          this.readyState = 2;
          this.error = e;
          this._fire("error");
          return;
        }
        this._converting = false;
        this.result = result;
        this.readyState = 2;
        this._fire("load");
      }, 0, false, []);
    }
    readAsText(blob) { this._read(blob, (b) => new TextDecoder().decode(blobOf(b))); }
    readAsArrayBuffer(blob) { this._read(blob, (b) => blobOf(b).slice().buffer); }
    readAsDataURL(blob) {
      this._read(blob, (b) => {
        // One native pass over the bytes: the base64 is built in Rust, not by chunks of
        // `String.fromCharCode` and `btoa`, which made a 1 MiB read the slow part of a tick.
        const encoded = n.bytesBase64(packedBytes(blobOf(b)));
        const type = b.type === "" ? "application/octet-stream" : b.type;
        return "data:" + type + ";base64," + encoded;
      });
    }
  }
  g.Blob = Blob;
  g.File = File;
  g.FileReader = FileReader;

  const isNodeLike = (v) => v === g || v === document || (typeof v.nodeType === "number" && v._id !== undefined);
  g.structuredClone = (value) => {
    const seen = new Map();
    const clone = (v) => {
      if (v === null || (typeof v !== "object" && typeof v !== "function")) {
        if (typeof v === "symbol") throw dce("a Symbol cannot be cloned");
        return v;
      }
      if (typeof v === "function") throw dce("a function cannot be cloned");
      if (isNodeLike(v)) throw dce("a DOM node cannot be cloned");
      if (seen.has(v)) return seen.get(v);
      let out;
      if (v instanceof Date) out = new Date(v.getTime());
      else if (v instanceof RegExp) out = new RegExp(v.source, v.flags);
      else if (v instanceof ArrayBuffer) out = v.slice(0);
      else if (ArrayBuffer.isView(v)) {
        const buf = clone(v.buffer);
        out = v instanceof DataView ? new DataView(buf, v.byteOffset, v.byteLength)
          : new v.constructor(buf, v.byteOffset, v.length);
      } else if (v instanceof Map) {
        out = new Map();
        seen.set(v, out);
        for (const [k, x] of v) out.set(clone(k), clone(x));
      } else if (v instanceof Set) {
        out = new Set();
        seen.set(v, out);
        for (const x of v) out.add(clone(x));
      } else if (v instanceof File) {
        out = new File([blobOf(v)], v.name, { type: v.type, lastModified: v.lastModified });
      } else if (v instanceof Blob) {
        out = new Blob([blobOf(v)], { type: v.type });
      } else if (v instanceof Error) {
        out = new Error(v.message);
        out.name = v.name;
      } else if (Array.isArray(v)) {
        out = new Array(v.length);
        seen.set(v, out);
        for (const k of Object.keys(v)) out[k] = clone(v[k]);
      } else {
        out = {};
        seen.set(v, out);
        for (const k of Object.keys(v)) out[k] = clone(v[k]);
      }
      seen.set(v, out);
      return out;
    };
    return clone(value);
  };

  // shortcut: a form's data set is its named, enabled text-like controls, checked checkboxes/radios (by
  // the `checked` attribute, not the live state) and the first or `selected` option of each `<select>`;
  // the shell's own submit data set (`interact::encode_form`) is not reachable from the prelude. No
  // files, no submitter. Upgrade by adding a native that returns that data set.
  const formPairs = (form) => {
    const out = [];
    for (const el of form.querySelectorAll("input,textarea,select")) {
      const name = el.getAttribute("name");
      if (!name || el.getAttribute("disabled") !== null) continue;
      const tag = el.tagName.toLowerCase();
      if (tag === "select") {
        const opts = el.querySelectorAll("option");
        const pick = opts.find((o) => o.getAttribute("selected") !== null) || opts[0];
        if (pick) out.push([name, pick.getAttribute("value") ?? pick.textContent]);
      } else if (tag === "textarea") {
        out.push([name, el.value]);
      } else {
        const type = (el.getAttribute("type") || "text").toLowerCase();
        if (["submit", "button", "reset", "image", "file"].includes(type)) continue;
        if (type === "checkbox" || type === "radio") {
          if (el.getAttribute("checked") !== null) out.push([name, el.getAttribute("value") ?? "on"]);
        } else {
          out.push([name, el.value]);
        }
      }
    }
    return out;
  };
  // A Blob or File entry stays the object itself — its bytes, name and type are what a multipart
  // part needs — while every other value is stored as its string, as before.
  const formValue = (v) => (v instanceof Blob ? v : String(v));
  class FormData {
    constructor(form) {
      this._p = form === undefined || form === null ? [] : formPairs(form);
    }
    append(k, v) { this._p.push([String(k), formValue(v)]); }
    set(k, v) {
      k = String(k);
      v = formValue(v);
      const i = this._p.findIndex((e) => e[0] === k);
      if (i < 0) { this._p.push([k, v]); return; }
      this._p[i][1] = v;
      this._p = this._p.filter((e, j) => j <= i || e[0] !== k);
    }
    get(k) { const e = this._p.find((x) => x[0] === String(k)); return e ? e[1] : null; }
    getAll(k) { return this._p.filter((x) => x[0] === String(k)).map((x) => x[1]); }
    has(k) { return this._p.some((x) => x[0] === String(k)); }
    delete(k) { this._p = this._p.filter((x) => x[0] !== String(k)); }
    forEach(fn, self) { for (const [k, v] of this._p) fn.call(self, v, k, this); }
    entries() { return this._p.map((e) => [e[0], e[1]])[Symbol.iterator](); }
    keys() { return this._p.map((e) => e[0])[Symbol.iterator](); }
    values() { return this._p.map((e) => e[1])[Symbol.iterator](); }
    [Symbol.iterator]() { return this.entries(); }
  }
  g.FormData = FormData;

  // --- Intl ------------------------------------------------------------------
  // QuickJS has no `Intl`, and pages format prices, dates and counts with it. This one formats in US
  // English whatever locale is asked for (`resolvedOptions().locale` is "en-US"), so a page gets a
  // readable answer rather than a `ReferenceError` that ends its script. Every table here is a
  // constant; nothing grows with what a page asks.
  {
    const range = (v, lo, hi, def, name) => {
      if (v === undefined) return def;
      const x = Math.floor(Number(v));
      if (!(x >= lo && x <= hi)) throw new RangeError(name + " value is out of range.");
      return x;
    };
    const pick = (v, allowed, def, name) => {
      if (v === undefined) return def;
      const s = String(v);
      if (!allowed.includes(s)) throw new RangeError("Value " + s + " out of range for " + name);
      return s;
    };
    const canonical = (tag) => {
      const t = String(tag);
      if (!/^[A-Za-z]{2,8}([-_][A-Za-z0-9]{1,8})*$/.test(t)) {
        throw new RangeError("Incorrect locale information provided");
      }
      return t.split(/[-_]/).map((p, i) => {
        if (i === 0) return p.toLowerCase();
        if (p.length === 4 && /^[A-Za-z]+$/.test(p)) return p[0].toUpperCase() + p.slice(1).toLowerCase();
        if (p.length === 2 || /^\d{3}$/.test(p)) return p.toUpperCase();
        return p.toLowerCase();
      }).join("-");
    };
    const localeList = (locales) => {
      if (locales === undefined) return [];
      const list = typeof locales === "string" ? [locales] : Array.from(locales);
      const out = [];
      for (const l of list) {
        const c = canonical(l);
        if (!out.includes(c)) out.push(c);
      }
      return out;
    };
    const supportedLocalesOf = (locales) => localeList(locales).filter((l) => l.split("-")[0] === "en");
    // A constructor that also answers a call without `new`, as the Intl constructors do.
    const ctor = (init) => {
      function C(locales, options) {
        if (!new.target) return new C(locales, options);
        localeList(locales);
        init(this, options === undefined ? {} : Object(options));
      }
      C.supportedLocalesOf = supportedLocalesOf;
      return C;
    };
    // A method a page may detach (`arr.sort(collator.compare)`): a getter that hands out one bound copy.
    const bound = (C, name, fn) => {
      Object.defineProperty(C.prototype, name, {
        get() {
          if (!this._bound) Object.defineProperty(this, "_bound", { value: {} });
          return this._bound[name] ??= fn.bind(this);
        },
        configurable: true,
      });
    };

    // --- numbers ---
    // bounded: constant
    const SYMBOLS = { USD: "$", EUR: "€", GBP: "£", JPY: "¥", INR: "₹", CNY: "CN¥", KRW: "₩",
      CAD: "CA$", AUD: "A$", MXN: "MX$", BRL: "R$", HKD: "HK$", NZD: "NZ$", ILS: "₪", VND: "₫",
      TWD: "NT$", PHP: "₱" };
    // bounded: constant
    const ZERO_DIGIT_CURRENCIES = ["JPY", "KRW", "VND", "CLP", "ISK", "UGX"];
    const group = (int) => int.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
    // The digits of |x| rounded as `o` asks, as [integer, fraction] strings.
    const digits = (a, o) => {
      let s;
      if (o.maxSig !== undefined) {
        s = Number(a.toPrecision(o.maxSig)).toString();
        if (/e/.test(s)) s = a >= 1 ? BigInt(Math.round(a)).toString() : a.toFixed(20);
      } else if (a >= 1e21) {
        s = BigInt(Math.round(a)).toString();
      } else {
        s = a.toFixed(o.maxFD);
      }
      let [int, frac = ""] = s.split(".");
      if (o.maxSig === undefined) {
        while (frac.length > o.minFD && frac.endsWith("0")) frac = frac.slice(0, -1);
      } else {
        frac = frac.replace(/0+$/, "");
      }
      while (int.length < o.minInt) int = "0" + int;
      return [int, frac];
    };
    // bounded: constant
    const COMPACT = [[1e12, "T"], [1e9, "B"], [1e6, "M"], [1e3, "K"]];
    const numberParts = (x, o) => {
      x = Number(x);
      const parts = [];
      const neg = x < 0 || Object.is(x, -0);
      const zeroSign = x === 0 && (o.signDisplay === "negative" || o.signDisplay === "exceptZero");
      if (neg && o.signDisplay !== "never" && !zeroSign) parts.push({ type: "minusSign", value: "-" });
      else if (!neg && o.signDisplay === "always" || (o.signDisplay === "exceptZero" && x > 0)) {
        parts.push({ type: "plusSign", value: "+" });
      }
      if (o.style === "currency") parts.push({ type: "currency", value: o.symbol });
      if (Number.isNaN(x)) {
        parts.push({ type: "nan", value: "NaN" });
      } else if (!Number.isFinite(x)) {
        parts.push({ type: "infinity", value: "∞" });
      } else {
        let a = Math.abs(x);
        const exponentStep = o.notation === "scientific" ? 1 : o.notation === "engineering" ? 3 : 0;
        let exponent = 0;
        if (exponentStep && a !== 0) {
          const [coefficient, power] = a.toExponential().split("e");
          // Scaling the exponent keeps even the largest finite percentages finite.
          const scaledPower = Number(power) + (o.style === "percent" ? 2 : 0);
          exponent = Math.floor(scaledPower / exponentStep) * exponentStep;
          a = Number(coefficient + "e" + (scaledPower - exponent));
        } else if (!exponentStep && o.style === "percent") {
          a *= 100;
        }
        let suffix = "";
        let d = o;
        if (o.notation === "compact") {
          for (const [div, sym] of COMPACT) {
            if (a >= div) { a /= div; suffix = sym; break; }
          }
          d = a < 100 ? Object.assign({}, o, { maxSig: 2 }) : Object.assign({}, o, { maxFD: 0, minFD: 0 });
        }
        let [int, frac] = digits(a, d);
        if (exponentStep && Number(int) >= 10 ** exponentStep) {
          exponent += exponentStep;
          [int, frac] = digits(1, d);
        }
        const ints = o.useGrouping ? group(int).split(",") : [int];
        ints.forEach((g, i) => {
          if (i) parts.push({ type: "group", value: "," });
          parts.push({ type: "integer", value: g });
        });
        if (frac) {
          parts.push({ type: "decimal", value: "." });
          parts.push({ type: "fraction", value: frac });
        }
        if (suffix) parts.push({ type: "compact", value: suffix });
        if (exponentStep) {
          parts.push({ type: "exponentSeparator", value: "E" });
          if (exponent < 0) parts.push({ type: "exponentMinusSign", value: "-" });
          parts.push({ type: "exponentInteger", value: String(Math.abs(exponent)) });
        }
      }
      if (o.style === "percent") parts.push({ type: "percentSign", value: "%" });
      return parts;
    };
    const NumberFormat = ctor((self, op) => {
      const style = pick(op.style, ["decimal", "percent", "currency", "unit"], "decimal", "style");
      let currency, symbol;
      if (style === "currency") {
        if (op.currency === undefined) throw new TypeError("Currency code is required with currency style.");
        currency = String(op.currency).toUpperCase();
        const display = pick(op.currencyDisplay, ["symbol", "narrowSymbol", "code", "name"], "symbol",
          "currencyDisplay");
        symbol = display === "code" || display === "name" || !SYMBOLS[currency]
          ? currency + "\u00a0" : SYMBOLS[currency];
      }
      const cur = style === "currency" ? (ZERO_DIGIT_CURRENCIES.includes(currency) ? 0 : 2) : null;
      const defMin = cur ?? 0;
      const defMax = cur ?? (style === "percent" ? 0 : 3);
      let minFD = range(op.minimumFractionDigits, 0, 100, undefined, "minimumFractionDigits");
      let maxFD = range(op.maximumFractionDigits, 0, 100, undefined, "maximumFractionDigits");
      if (minFD === undefined) minFD = Math.min(defMin, maxFD ?? defMin);
      if (maxFD === undefined) maxFD = Math.max(defMax, minFD);
      if (minFD > maxFD) throw new RangeError("maximumFractionDigits value is out of range.");
      Object.defineProperty(self, "_o", {
        value: {
          style, currency, symbol, minFD, maxFD,
          minInt: range(op.minimumIntegerDigits, 1, 21, 1, "minimumIntegerDigits"),
          maxSig: range(op.maximumSignificantDigits, 1, 21, undefined, "maximumSignificantDigits"),
          useGrouping: op.useGrouping === undefined ? true : op.useGrouping !== false && op.useGrouping !== "false",
          notation: pick(op.notation, ["standard", "scientific", "engineering", "compact"], "standard", "notation"),
          signDisplay: pick(op.signDisplay, ["auto", "never", "always", "exceptZero", "negative"], "auto",
            "signDisplay"),
          unit: op.unit === undefined ? undefined : String(op.unit),
        },
      });
    });
    const numberText = (nf, x) => {
      const t = numberParts(typeof x === "bigint" ? Number(x) : x, nf._o).map((p) => p.value).join("");
      return nf._o.style === "unit" && nf._o.unit ? t + " " + nf._o.unit : t;
    };
    bound(NumberFormat, "format", function (x) { return numberText(this, x); });
    NumberFormat.prototype.formatToParts = function (x) { return numberParts(x, this._o); };
    NumberFormat.prototype.resolvedOptions = function () {
      const o = this._o;
      const r = { locale: "en-US", numberingSystem: "latn", style: o.style };
      if (o.currency) r.currency = o.currency;
      if (o.unit) r.unit = o.unit;
      Object.assign(r, {
        minimumIntegerDigits: o.minInt, minimumFractionDigits: o.minFD, maximumFractionDigits: o.maxFD,
        useGrouping: o.useGrouping ? "auto" : false, notation: o.notation, signDisplay: o.signDisplay,
      });
      if (o.maxSig !== undefined) r.maximumSignificantDigits = o.maxSig;
      return r;
    };

    // --- dates ---
    // bounded: constant
    const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August",
      "September", "October", "November", "December"];
    // bounded: constant
    const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    // The zone as [name, minutes east of UTC]; a name this build cannot convert to keeps the local
    // clock's offset.
    const localOffset = () => -new Date().getTimezoneOffset();
    const zone = (tz) => {
      if (tz === undefined) {
        const off = localOffset();
        if (off === 0) return ["UTC", 0];
        return [off % 60 ? "UTC" : "Etc/GMT" + (off > 0 ? "-" : "+") + Math.abs(off / 60), off];
      }
      const s = String(tz);
      if (/^(utc|gmt|etc\/utc|etc\/gmt|etc\/uct|uct|zulu|etc\/zulu)$/i.test(s)) return ["UTC", 0];
      const m = /^etc\/gmt([+-])(\d{1,2})$/i.exec(s);
      if (m) return ["Etc/GMT" + m[1] + Number(m[2]), (m[1] === "+" ? -60 : 60) * Number(m[2])];
      if (!/^[A-Za-z_]+(\/[A-Za-z0-9_+-]+)*$/.test(s)) throw new RangeError("Invalid time zone specified: " + s);
      return [s, null];
    };
    const STYLES = ["full", "long", "medium", "short"];
    const DateTimeFormat = ctor((self, op) => {
      const o = {};
      for (const k of ["weekday", "era", "year", "month", "day", "hour", "minute", "second", "timeZoneName"]) {
        if (op[k] !== undefined) o[k] = String(op[k]);
      }
      o.dateStyle = pick(op.dateStyle, STYLES, undefined, "dateStyle");
      o.timeStyle = pick(op.timeStyle, STYLES, undefined, "timeStyle");
      const cycle = op.hourCycle === undefined ? undefined : String(op.hourCycle);
      o.hour12 = op.hour12 !== undefined ? !!op.hour12 : cycle ? cycle === "h12" || cycle === "h11" : true;
      [o.timeZone, o.offset] = zone(op.timeZone);
      const fill = op._defaults ?? "date";
      const anyDate = o.weekday || o.year || o.month || o.day;
      const anyTime = o.hour || o.minute || o.second;
      if (!anyDate && !anyTime && !o.dateStyle && !o.timeStyle) {
        if (fill === "date" || fill === "all") Object.assign(o, { year: "numeric", month: "numeric", day: "numeric" });
        if (fill === "time" || fill === "all") Object.assign(o, { hour: "numeric", minute: "2-digit", second: "2-digit" });
      }
      Object.defineProperty(self, "_o", { value: o });
    });
    const toDate = (d) => {
      const t = d === undefined ? Date.now() : d instanceof Date ? d.getTime() : Number(d);
      if (!Number.isFinite(t)) throw new RangeError("Invalid time value");
      return t;
    };
    const two = (v) => String(v).padStart(2, "0");
    const dateParts = (o, t) => {
      const off = o.offset ?? -new Date(t).getTimezoneOffset();
      const z = new Date(t + off * 60000);
      const f = { y: z.getUTCFullYear(), mo: z.getUTCMonth(), d: z.getUTCDate(), wd: z.getUTCDay(),
        h: z.getUTCHours(), mi: z.getUTCMinutes(), s: z.getUTCSeconds() };
      let wd = o.weekday, y = o.year, mo = o.month, d = o.day, h = o.hour, mi = o.minute, s = o.second;
      let tzn = o.timeZoneName;
      if (o.dateStyle) {
        if (o.dateStyle === "full") [wd, y, mo, d] = ["long", "numeric", "long", "numeric"];
        else if (o.dateStyle === "long") [y, mo, d] = ["numeric", "long", "numeric"];
        else if (o.dateStyle === "medium") [y, mo, d] = ["numeric", "short", "numeric"];
        else [y, mo, d] = ["2-digit", "numeric", "numeric"];
      }
      if (o.timeStyle) {
        [h, mi] = ["numeric", "2-digit"];
        if (o.timeStyle !== "short") s = "2-digit";
        if (o.timeStyle === "full") tzn = "long";
        else if (o.timeStyle === "long") tzn = "short";
      }
      const out = [];
      const lit = (v) => out.push({ type: "literal", value: v });
      const put = (type, value) => out.push({ type, value: String(value) });
      const year = () => (y === "2-digit" ? two(f.y % 100) : f.y);
      const wdName = () => (wd === "long" ? DAYS[f.wd] : wd === "narrow" ? DAYS[f.wd][0] : DAYS[f.wd].slice(0, 3));
      // The date half: numeric months as M/D/Y, named months as "Month D, Y".
      if (wd) {
        put("weekday", wdName());
        if (y || mo || d) lit(", ");
      }
      if (mo && (mo === "numeric" || mo === "2-digit")) {
        const bits = [];
        bits.push(["month", mo === "2-digit" ? two(f.mo + 1) : f.mo + 1]);
        if (d) bits.push(["day", d === "2-digit" ? two(f.d) : f.d]);
        if (y) bits.push(["year", year()]);
        bits.forEach(([k, v], i) => { if (i) lit("/"); put(k, v); });
      } else if (mo) {
        put("month", mo === "long" ? MONTHS[f.mo] : mo === "narrow" ? MONTHS[f.mo][0] : MONTHS[f.mo].slice(0, 3));
        if (d) { lit(" "); put("day", d === "2-digit" ? two(f.d) : f.d); }
        if (y) { lit(d ? ", " : " "); put("year", year()); }
      } else {
        if (d) put("day", d === "2-digit" ? two(f.d) : f.d);
        if (y) { if (d) lit("/"); put("year", year()); }
      }
      if (h || mi || s) {
        if (out.length) lit(o.dateStyle === "full" || o.dateStyle === "long" ? " at " : ", ");
        const twelve = o.hour12;
        if (h) {
          const hv = twelve ? (f.h % 12 || 12) : f.h;
          put("hour", h === "2-digit" || (!twelve && (mi || s)) ? two(hv) : hv);
        }
        if (mi) { if (h) lit(":"); put("minute", h ? two(f.mi) : f.mi); }
        if (s) { if (h || mi) lit(":"); put("second", h || mi ? two(f.s) : f.s); }
        if (h && twelve) { lit(" "); put("dayPeriod", f.h < 12 ? "AM" : "PM"); }
      }
      if (tzn) {
        if (out.length) lit(" ");
        const offMin = off;
        const name = o.timeZone === "UTC" && offMin === 0
          ? (tzn === "long" ? "Coordinated Universal Time" : "UTC")
          : "GMT" + (offMin ? (offMin > 0 ? "+" : "-") + Math.floor(Math.abs(offMin) / 60)
            + (Math.abs(offMin) % 60 ? ":" + two(Math.abs(offMin) % 60) : "") : "");
        put("timeZoneName", name);
      }
      return out;
    };
    bound(DateTimeFormat, "format", function (d) {
      return dateParts(this._o, toDate(d)).map((p) => p.value).join("");
    });
    DateTimeFormat.prototype.formatToParts = function (d) { return dateParts(this._o, toDate(d)); };
    DateTimeFormat.prototype.formatRange = function (a, b) { return this.format(a) + " – " + this.format(b); };
    DateTimeFormat.prototype.resolvedOptions = function () {
      const o = this._o;
      const r = { locale: "en-US", calendar: "gregory", numberingSystem: "latn", timeZone: o.timeZone };
      for (const k of ["hour12", "weekday", "era", "year", "month", "day", "hour", "minute", "second",
        "timeZoneName", "dateStyle", "timeStyle"]) {
        if (o[k] !== undefined && (k !== "hour12" || o.hour || o.timeStyle)) r[k] = o[k];
      }
      if (r.hour12 !== undefined) r.hourCycle = r.hour12 ? "h12" : "h23";
      return r;
    };

    // --- plurals ---
    const PluralRules = ctor((self, op) => {
      Object.defineProperty(self, "_type", { value: pick(op.type, ["cardinal", "ordinal"], "cardinal", "type") });
    });
    PluralRules.prototype.select = function (x) {
      const n = Math.abs(Number(x));
      if (this._type === "ordinal") {
        const t = n % 10, h = n % 100;
        if (t === 1 && h !== 11) return "one";
        if (t === 2 && h !== 12) return "two";
        if (t === 3 && h !== 13) return "few";
        return "other";
      }
      return n === 1 ? "one" : "other";
    };
    PluralRules.prototype.selectRange = function () { return "other"; };
    PluralRules.prototype.resolvedOptions = function () {
      return { locale: "en-US", type: this._type, pluralCategories:
        this._type === "ordinal" ? ["few", "one", "two", "other"] : ["one", "other"] };
    };

    // --- sorting ---
    // Primary: letters without accents or case; then accents; then lowercase before uppercase.
    const stripMarks = (s) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "");
    const chunks = (s) => s.match(/\d+|\D+/g) ?? [];
    const plain = (a, b, numeric) => {
      if (!numeric) return a < b ? -1 : a > b ? 1 : 0;
      const x = chunks(a), y = chunks(b);
      for (let i = 0; i < Math.min(x.length, y.length); i++) {
        if (x[i] === y[i]) continue;
        const dx = /^\d/.test(x[i]), dy = /^\d/.test(y[i]);
        if (dx && dy) {
          const c = Number(x[i]) - Number(y[i]);
          if (c) return c < 0 ? -1 : 1;
          continue;
        }
        return x[i] < y[i] ? -1 : 1;
      }
      return x.length === y.length ? 0 : x.length < y.length ? -1 : 1;
    };
    const collate = (o, a, b) => {
      a = String(a); b = String(b);
      if (a === b) return 0;
      const base = plain(stripMarks(a).toLowerCase(), stripMarks(b).toLowerCase(), o.numeric);
      if (base || o.sensitivity === "base") return base;
      if (o.sensitivity !== "case") {
        const accent = plain(a.normalize("NFD").toLowerCase(), b.normalize("NFD").toLowerCase(), o.numeric);
        if (accent || o.sensitivity === "accent") return accent;
      }
      for (let i = 0; i < Math.min(a.length, b.length); i++) {
        if (a[i] !== b[i] && a[i].toLowerCase() === b[i].toLowerCase()) {
          const lower = a[i] === a[i].toLowerCase();
          return (o.caseFirst === "upper") === lower ? 1 : -1;
        }
      }
      return a < b ? -1 : 1;
    };
    const Collator = ctor((self, op) => {
      Object.defineProperty(self, "_o", {
        value: {
          numeric: !!op.numeric,
          sensitivity: pick(op.sensitivity, ["base", "accent", "case", "variant"], "variant", "sensitivity"),
          caseFirst: pick(op.caseFirst, ["upper", "lower", "false"], "false", "caseFirst"),
          usage: pick(op.usage, ["sort", "search"], "sort", "usage"),
        },
      });
    });
    bound(Collator, "compare", function (a, b) { return collate(this._o, a, b); });
    Collator.prototype.resolvedOptions = function () {
      return Object.assign({ locale: "en-US", ignorePunctuation: false, collation: "default" }, this._o);
    };

    // --- relative time and lists ---
    // bounded: constant
    const UNITS = ["second", "minute", "hour", "day", "week", "month", "quarter", "year"];
    // bounded: constant
    const SHORT_UNITS = { second: "sec.", minute: "min.", hour: "hr.", day: "day", week: "wk.",
      month: "mo.", quarter: "qtr.", year: "yr." };
    // bounded: constant
    const AUTO = { day: ["yesterday", "today", "tomorrow"], second: [null, "now", null] };
    const RelativeTimeFormat = ctor((self, op) => {
      Object.defineProperty(self, "_o", {
        value: {
          numeric: pick(op.numeric, ["always", "auto"], "always", "numeric"),
          style: pick(op.style, ["long", "short", "narrow"], "long", "style"),
        },
      });
    });
    const relParts = (o, v, unit) => {
      let u = String(unit);
      if (u.endsWith("s")) u = u.slice(0, -1);
      if (!UNITS.includes(u)) throw new RangeError("Invalid unit argument for format() '" + unit + "'");
      v = Number(v);
      if (!Number.isFinite(v)) throw new RangeError("Invalid value");
      if (o.numeric === "auto" && (v === -1 || v === 0 || v === 1)) {
        const word = AUTO[u]?.[v + 1] ?? (u === "hour" || u === "minute" ? (v === 0 ? "this " + u : null)
          : ["last ", "this ", "next "][v + 1] + u);
        if (word) return [{ type: "literal", value: word }];
      }
      const a = Math.abs(v);
      const num = new NumberFormat().format(a);
      let name = o.style === "long" ? u : SHORT_UNITS[u];
      if (a !== 1) name = o.style === "long" || name === "day" ? name + "s" : name === "qtr." ? "qtrs." : name;
      const past = v < 0 || Object.is(v, -0);
      const parts = [{ type: "integer", value: num, unit: u }];
      if (past) return [...parts, { type: "literal", value: " " + name + " ago" }];
      return [{ type: "literal", value: "in " }, ...parts, { type: "literal", value: " " + name }];
    };
    RelativeTimeFormat.prototype.format = function (v, unit) {
      return relParts(this._o, v, unit).map((p) => p.value).join("");
    };
    RelativeTimeFormat.prototype.formatToParts = function (v, unit) { return relParts(this._o, v, unit); };
    RelativeTimeFormat.prototype.resolvedOptions = function () {
      return Object.assign({ locale: "en-US", numberingSystem: "latn" }, this._o);
    };
    const ListFormat = ctor((self, op) => {
      Object.defineProperty(self, "_o", {
        value: {
          type: pick(op.type, ["conjunction", "disjunction", "unit"], "conjunction", "type"),
          style: pick(op.style, ["long", "short", "narrow"], "long", "style"),
        },
      });
    });
    const listParts = (o, list) => {
      const items = Array.from(list, String);
      const word = o.type === "disjunction" ? "or" : o.type === "unit" || o.style === "narrow" ? ""
        : o.style === "short" ? "&" : "and";
      const out = [];
      items.forEach((v, i) => {
        if (i) {
          const last = i === items.length - 1;
          const sep = !last || !word ? ", " : items.length === 2 ? " " + word + " " : ", " + word + " ";
          out.push({ type: "literal", value: sep });
        }
        out.push({ type: "element", value: v });
      });
      return out;
    };
    ListFormat.prototype.format = function (list) { return listParts(this._o, list).map((p) => p.value).join(""); };
    ListFormat.prototype.formatToParts = function (list) { return listParts(this._o, list); };
    ListFormat.prototype.resolvedOptions = function () { return Object.assign({ locale: "en-US" }, this._o); };

    const Intl = {
      getCanonicalLocales: (l) => localeList(l),
      supportedValuesOf: () => [],
      NumberFormat, DateTimeFormat, PluralRules, Collator, RelativeTimeFormat, ListFormat,
    };
    Object.defineProperty(Intl, Symbol.toStringTag, { value: "Intl" });
    Object.defineProperty(g, "Intl", { value: Intl, writable: true, configurable: true });

    // The built-in locale methods answer through the same formatters.
    const method = (proto, name, fn) =>
      Object.defineProperty(proto, name, { value: fn, writable: true, configurable: true });
    method(Number.prototype, "toLocaleString", function (l, o) { return new NumberFormat(l, o).format(Number(this)); });
    method(BigInt.prototype, "toLocaleString", function (l, o) {
      const s = this.toString();
      return s.startsWith("-") ? "-" + group(s.slice(1)) : group(s);
    });
    const dateMethod = (name, fill) => method(Date.prototype, name, function (l, o) {
      if (Number.isNaN(this.getTime())) return "Invalid Date";
      return new DateTimeFormat(l, Object.assign({}, o, { _defaults: fill })).format(this);
    });
    dateMethod("toLocaleString", "all");
    dateMethod("toLocaleDateString", "date");
    dateMethod("toLocaleTimeString", "time");
    const plainCollator = new Collator();
    method(String.prototype, "localeCompare", function (that, l, o) {
      return (l === undefined && o === undefined ? plainCollator : new Collator(l, o)).compare(String(this), that);
    });
  }
  // --- Range -----------------------------------------------------------------
  // `document.createRange()` and `new Range()`: a pair of boundary points over the tree. The
  // contents operations handle what editors and highlighters do — text within one node, whole
  // nodes, and text cut at either end of a span — but a partly selected element in the middle of a
  // span is copied or removed whole rather than split. `createContextualFragment` parses markup the
  // way `innerHTML` does, so its scripts do not run.
  {
    const lengthOf = (node) => (node.nodeType === 3 || node.nodeType === 8 ? node.data.length : node.childNodes.length);
    const indexOf = (node) => (node.parentNode ? node.parentNode.childNodes.indexOf(node) : 0);
    // -1 when (a, ao) comes before (b, bo), 0 when they are the same point, 1 when it comes after.
    const cmp = (a, ao, b, bo) => {
      if (a === b) return Math.sign(ao - bo);
      const pos = a.compareDocumentPosition(b);
      if (pos & 1) return -1;
      if (pos & 4) {
        if (pos & 16) {
          let child = b;
          while (child.parentNode !== a) child = child.parentNode;
          return indexOf(child) < ao ? 1 : -1;
        }
        return -1;
      }
      return -cmp(b, bo, a, ao);
    };
    const check = (node, offset) => {
      if (!(node instanceof Node)) throw new TypeError("Range: the boundary is not a Node");
      if (node.nodeType === 10) throw new DOMException("The node is a doctype.", "InvalidNodeTypeError");
      const o = Number(offset);
      if (!(o >= 0 && o <= lengthOf(node))) {
        throw new DOMException("The offset " + offset + " is larger than the node's length.", "IndexSizeError");
      }
      return Math.floor(o);
    };
    const isText = (node) => node.nodeType === 3 || node.nodeType === 8;
    // Every node in `root`'s subtree, in tree order.
    const descendants = (root) => {
      const out = [];
      const stack = [...root.childNodes].reverse();
      while (stack.length) {
        const k = stack.pop();
        out.push(k);
        for (let i = k.childNodes.length - 1; i >= 0; i--) stack.push(k.childNodes[i]);
      }
      return out;
    };
    class Range {
      constructor() {
        const root = document.documentElement;
        this._sc = root; this._so = 0; this._ec = root; this._eo = 0;
      }
      get startContainer() { return this._sc; }
      get startOffset() { return this._so; }
      get endContainer() { return this._ec; }
      get endOffset() { return this._eo; }
      get collapsed() { return this._sc === this._ec && this._so === this._eo; }
      get commonAncestorContainer() {
        const up = new Set();
        for (let e = this._sc; e instanceof Node; e = e.parentNode) up.add(e);
        for (let e = this._ec; e instanceof Node; e = e.parentNode) if (up.has(e)) return e;
        return this._sc;
      }
      setStart(node, offset) {
        const o = check(node, offset);
        this._sc = node; this._so = o;
        if (cmp(node, o, this._ec, this._eo) > 0) { this._ec = node; this._eo = o; }
      }
      setEnd(node, offset) {
        const o = check(node, offset);
        this._ec = node; this._eo = o;
        if (cmp(node, o, this._sc, this._so) < 0) { this._sc = node; this._so = o; }
      }
      setStartBefore(node) { this.setStart(node.parentNode, indexOf(node)); }
      setStartAfter(node) { this.setStart(node.parentNode, indexOf(node) + 1); }
      setEndBefore(node) { this.setEnd(node.parentNode, indexOf(node)); }
      setEndAfter(node) { this.setEnd(node.parentNode, indexOf(node) + 1); }
      selectNode(node) {
        const parent = node.parentNode;
        if (!parent) throw new DOMException("The node has no parent.", "InvalidNodeTypeError");
        const i = indexOf(node);
        this.setStart(parent, i);
        this.setEnd(parent, i + 1);
      }
      selectNodeContents(node) {
        check(node, 0);
        this._sc = node; this._so = 0; this._ec = node; this._eo = lengthOf(node);
      }
      collapse(toStart = false) {
        if (toStart) { this._ec = this._sc; this._eo = this._so; }
        else { this._sc = this._ec; this._so = this._eo; }
      }
      cloneRange() {
        const r = new Range();
        r._sc = this._sc; r._so = this._so; r._ec = this._ec; r._eo = this._eo;
        return r;
      }
      detach() {}
      compareBoundaryPoints(how, other) {
        const [a, ao] = how === 0 || how === 3 ? [this._sc, this._so] : [this._ec, this._eo];
        const [b, bo] = how === 0 || how === 1 ? [other._sc, other._so] : [other._ec, other._eo];
        return cmp(a, ao, b, bo);
      }
      comparePoint(node, offset) {
        const o = check(node, offset);
        if (cmp(node, o, this._sc, this._so) < 0) return -1;
        if (cmp(node, o, this._ec, this._eo) > 0) return 1;
        return 0;
      }
      isPointInRange(node, offset) {
        try { return this.comparePoint(node, offset) === 0; } catch (_) { return false; }
      }
      intersectsNode(node) {
        const parent = node.parentNode;
        if (!parent) return true;
        const i = indexOf(node);
        return cmp(parent, i, this._ec, this._eo) < 0 && cmp(parent, i + 1, this._sc, this._so) > 0;
      }
      // The nodes wholly inside the range whose parent is not, in tree order.
      _contained() {
        const all = descendants(this.commonAncestorContainer);
        const inside = new Set();
        const top = [];
        for (const k of all) {
          const parent = k.parentNode;
          const i = indexOf(k);
          if (cmp(parent, i, this._sc, this._so) >= 0 && cmp(parent, i + 1, this._ec, this._eo) <= 0) {
            inside.add(k);
            if (!inside.has(parent)) top.push(k);
          }
        }
        return top;
      }
      toString() {
        if (this._sc === this._ec && isText(this._sc)) return this._sc.data.slice(this._so, this._eo);
        let s = "";
        if (isText(this._sc)) s += this._sc.data.slice(this._so);
        for (const k of descendants(this.commonAncestorContainer)) {
          if (k.nodeType !== 3 || k === this._sc || k === this._ec) continue;
          if (cmp(k, 0, this._sc, this._so) >= 0 && cmp(k, k.data.length, this._ec, this._eo) <= 0) s += k.data;
        }
        if (isText(this._ec)) s += this._ec.data.slice(0, this._eo);
        return s;
      }
      cloneContents() {
        const f = document.createDocumentFragment();
        if (this._sc === this._ec && isText(this._sc)) {
          f.appendChild(document.createTextNode(this._sc.data.slice(this._so, this._eo)));
          return f;
        }
        if (isText(this._sc)) f.appendChild(document.createTextNode(this._sc.data.slice(this._so)));
        for (const k of this._contained()) f.appendChild(k.cloneNode(true));
        if (isText(this._ec)) f.appendChild(document.createTextNode(this._ec.data.slice(0, this._eo)));
        return f;
      }
      deleteContents() {
        const [sc, so, ec, eo] = [this._sc, this._so, this._ec, this._eo];
        if (sc === ec && isText(sc)) {
          sc.data = sc.data.slice(0, so) + sc.data.slice(eo);
          this.collapse(true);
          return;
        }
        const doomed = this._contained();
        // The range collapses to its old start, which stays in the tree: only nodes wholly inside
        // the range go, and the start container is never one of them.
        for (const k of doomed) if (k.parentNode) k.parentNode.removeChild(k);
        if (isText(sc)) sc.data = sc.data.slice(0, so);
        if (isText(ec)) ec.data = ec.data.slice(eo);
        this._sc = sc; this._so = Math.min(so, lengthOf(sc));
        this.collapse(true);
      }
      extractContents() {
        const f = this.cloneContents();
        this.deleteContents();
        return f;
      }
      insertNode(node) {
        let parent, ref;
        if (isText(this._sc)) {
          parent = this._sc.parentNode;
          ref = this._so === 0 ? this._sc : this._so >= this._sc.data.length ? this._sc.nextSibling
            : this._sc.splitText(this._so);
        } else {
          parent = this._sc;
          ref = parent.childNodes[this._so] ?? null;
        }
        if (!parent) throw new DOMException("The range has no parent to insert into.", "HierarchyRequestError");
        const wasCollapsed = this.collapsed;
        parent.insertBefore(node, ref);
        if (wasCollapsed) {
          this._ec = parent;
          this._eo = ref ? indexOf(ref) : parent.childNodes.length;
        }
      }
      surroundContents(wrapper) {
        const contents = this.extractContents();
        while (wrapper.firstChild) wrapper.removeChild(wrapper.firstChild);
        wrapper.appendChild(contents);
        this.insertNode(wrapper);
        this.selectNode(wrapper);
      }
      createContextualFragment(markup) {
        const holder = document.createElement("div");
        holder.innerHTML = String(markup);
        const f = document.createDocumentFragment();
        while (holder.firstChild) f.appendChild(holder.firstChild);
        return f;
      }
      // No layout box is read for a range: a zero rect and no rects.
      getBoundingClientRect() {
        return { x: 0, y: 0, width: 0, height: 0, top: 0, right: 0, bottom: 0, left: 0, toJSON() { return {}; } };
      }
      getClientRects() { return []; }
    }
    Object.assign(Range, { START_TO_START: 0, START_TO_END: 1, END_TO_END: 2, END_TO_START: 3 });
    g.Range = Range;
    document.createRange = () => new Range();
  }
  // --- indexedDB (D375): kept in this document's memory for its run, never on disk. Requests run one
  // at a time in their transaction, each as a microtask after the last one's events, so a request a
  // promise continuation makes still joins its transaction; a transaction commits from a timer once
  // its queue is empty, after every microtask has had its turn, and an abort puts back the records
  // (and for an upgrade, the schema) it started with. Transactions are not isolated from each other.
  const idbClone = g.structuredClone;
  const idbErr = (name, message) => new DOMException(message, name);
  const keyType = (k) => {
    if (typeof k === "number") return Number.isNaN(k) ? 0 : 1;
    if (k instanceof Date) return Number.isNaN(k.getTime()) ? 0 : 2;
    if (typeof k === "string") return 3;
    if (k instanceof ArrayBuffer || ArrayBuffer.isView(k)) return 4;
    if (Array.isArray(k)) return 5;
    return 0;
  };
  const validKey = (k, depth) => {
    const t = keyType(k);
    if (t !== 5) return t !== 0;
    return depth < 32 && k.every((x) => validKey(x, depth + 1));
  };
  const keyBytes = (k) => (k instanceof ArrayBuffer ? new Uint8Array(k) : new Uint8Array(k.buffer, k.byteOffset, k.byteLength));
  const copyKey = (k) => {
    const t = keyType(k);
    if (t === 2) return new Date(k.getTime());
    if (t === 4) return keyBytes(k).slice().buffer;
    if (t === 5) return k.map(copyKey);
    return k;
  };
  const keyOf = (k) => {
    if (!validKey(k, 0)) throw idbErr("DataError", "the value is not a valid key");
    return copyKey(k);
  };
  // The spec's order: numbers, then dates, strings, binary and arrays, each in its own order.
  const idbCmp = (a, b) => {
    const ta = keyType(a);
    const tb = keyType(b);
    if (ta !== tb) return ta < tb ? -1 : 1;
    if (ta === 2) return idbCmp(a.getTime(), b.getTime());
    if (ta === 4) {
      const x = keyBytes(a);
      const y = keyBytes(b);
      for (let i = 0; i < Math.min(x.length, y.length); i++) if (x[i] !== y[i]) return x[i] < y[i] ? -1 : 1;
      return x.length === y.length ? 0 : x.length < y.length ? -1 : 1;
    }
    if (ta === 5) {
      for (let i = 0; i < Math.min(a.length, b.length); i++) {
        const c = idbCmp(a[i], b[i]);
        if (c) return c;
      }
      return a.length === b.length ? 0 : a.length < b.length ? -1 : 1;
    }
    return a < b ? -1 : a > b ? 1 : 0;
  };
  class IDBKeyRange {
    constructor(lower, upper, lowerOpen, upperOpen) {
      this.lower = lower;
      this.upper = upper;
      this.lowerOpen = !!lowerOpen;
      this.upperOpen = !!upperOpen;
    }
    includes(key) {
      const k = keyOf(key);
      if (this.lower !== undefined) {
        const c = idbCmp(k, this.lower);
        if (c < 0 || (c === 0 && this.lowerOpen)) return false;
      }
      if (this.upper !== undefined) {
        const c = idbCmp(k, this.upper);
        if (c > 0 || (c === 0 && this.upperOpen)) return false;
      }
      return true;
    }
    static only(v) { const k = keyOf(v); return new IDBKeyRange(k, k, false, false); }
    static lowerBound(v, open) { return new IDBKeyRange(keyOf(v), undefined, open, true); }
    static upperBound(v, open) { return new IDBKeyRange(undefined, keyOf(v), true, open); }
    static bound(l, u, lo, uo) {
      const a = keyOf(l);
      const b = keyOf(u);
      const c = idbCmp(a, b);
      if (c > 0 || (c === 0 && (lo || uo))) throw idbErr("DataError", "the lower bound is above the upper");
      return new IDBKeyRange(a, b, lo, uo);
    }
  }
  const toRange = (q, required) => {
    if (q instanceof IDBKeyRange) return q;
    if (q === undefined || q === null) {
      if (required) throw idbErr("DataError", "a key or key range is required");
      return null;
    }
    return IDBKeyRange.only(q);
  };
  const inRange = (range, k) => !range || range.includes(k);
  // A key path's value in `v`: a dotted string ("" is the value itself), or an array of paths whose
  // values make an array key; undefined where any part is missing.
  const extract = (v, path) => {
    if (Array.isArray(path)) {
      const out = path.map((p) => extract(v, p));
      return out.some((x) => x === undefined) ? undefined : out;
    }
    if (path === "") return v;
    let cur = v;
    for (const part of path.split(".")) {
      if (cur === null || typeof cur !== "object" || !(part in cur)) return undefined;
      cur = cur[part];
    }
    return cur;
  };
  const inject = (v, path, key) => {
    const parts = path.split(".");
    let cur = v;
    for (const part of parts.slice(0, -1)) {
      if (cur[part] === undefined) cur[part] = {};
      cur = cur[part];
    }
    cur[parts[parts.length - 1]] = key;
  };
  const checkPath = (path) => {
    const ok = (p) => typeof p === "string" && (p === "" || p.split(".").every((s) => /^[A-Za-z_$][A-Za-z0-9_$]*$/.test(s)));
    if (path === null || path === undefined) return null;
    if (Array.isArray(path)) {
      if (!path.length || !path.every(ok)) throw idbErr("SyntaxError", "not a valid key path");
      return path.slice();
    }
    const p = String(path);
    if (!ok(p)) throw idbErr("SyntaxError", "not a valid key path");
    return p;
  };
  // The position of key `k` in a store's sorted records: where it is, or where it would go.
  const locate = (records, k) => {
    let lo = 0;
    let hi = records.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      const c = idbCmp(records[mid].k, k);
      if (c === 0) return { i: mid, found: true };
      if (c < 0) lo = mid + 1; else hi = mid;
    }
    return { i: lo, found: false };
  };
  // An index's keys for one value: none when the path is missing or not a key, one per distinct valid
  // element for a multi-entry index over an array.
  const indexKeys = (idx, v) => {
    const raw = extract(v, idx.keyPath);
    if (raw === undefined) return [];
    if (idx.multiEntry && Array.isArray(raw)) {
      const keys = [];
      for (const x of raw) if (validKey(x, 0) && !keys.some((y) => idbCmp(x, y) === 0)) keys.push(copyKey(x));
      return keys;
    }
    return validKey(raw, 0) ? [copyKey(raw)] : [];
  };
  // An index's entries, sorted by its key and then the record's key; built from the records on each
  // call, so nothing has to be kept in step with a write or rolled back with an abort.
  const indexEntries = (store, idx) => {
    const out = [];
    for (const r of store.records) for (const k of indexKeys(idx, r.v)) out.push({ k, pk: r.k, v: r.v });
    out.sort((a, b) => idbCmp(a.k, b.k) || idbCmp(a.pk, b.pk));
    return out;
  };
  const strList = (names) => {
    const a = Array.from(names).sort();
    Object.defineProperty(a, "contains", { value: (x) => a.includes(String(x)) });
    Object.defineProperty(a, "item", { value: (i) => (a[i] === undefined ? null : a[i]) });
    return a;
  };
  const idbFire = (target, type, init, path) => {
    const ev = init instanceof Ev ? init : new Ev(type, Object.assign({ cancelable: false }, init));
    ev.target = target;
    walk(ev, path || [target]);
    return ev;
  };
  class IDBVersionChangeEvent extends Ev {
    constructor(type, init = {}) {
      super(type, init);
      this.oldVersion = init.oldVersion === undefined ? 0 : init.oldVersion;
      this.newVersion = init.newVersion === undefined ? null : init.newVersion;
    }
  }
  class IDBRequest extends EventTarget {
    constructor(source, tx) {
      super();
      this.source = source;
      this.transaction = tx;
      this.readyState = "pending";
      this.result = undefined;
      this.error = null;
      this.onsuccess = this.onerror = null;
    }
  }
  class IDBOpenDBRequest extends IDBRequest {
    constructor() {
      super(null, null);
      this.onupgradeneeded = this.onblocked = null;
    }
  }
  // A store's records, and for an upgrade its whole schema, as they were: record objects are never
  // changed in place (a write puts a new one), so a copy of each array is enough.
  const copySchema = (stores) => {
    const out = new Map();
    for (const [name, s] of stores) out.set(name, Object.assign({}, s, { records: s.records.slice(), indexes: new Map(s.indexes) }));
    return out;
  };
  class IDBTransaction extends EventTarget {
    constructor(db, names, mode) {
      super();
      this.db = db;
      this.mode = mode;
      this.error = null;
      this.oncomplete = this.onerror = this.onabort = null;
      this._names = names;
      this._queue = [];
      this._done = false;
      this._stepping = false;
      this._settling = false;
      const rec = db._rec;
      if (mode === "versionchange") {
        this._schema = { version: rec.version, stores: copySchema(rec.stores) };
      } else if (mode === "readwrite") {
        this._snap = new Map(names.map((name) => {
          const s = rec.stores.get(name);
          return [name, { records: s.records.slice(), current: s.current }];
        }));
      }
      db._txs.add(this);
      this._kick();
    }
    get objectStoreNames() {
      return strList(this.mode === "versionchange" ? this.db._rec.stores.keys() : this._names);
    }
    get durability() { return "default"; }
    objectStore(name) {
      if (this._done) throw idbErr("InvalidStateError", "the transaction has finished");
      name = String(name);
      const inScope = this.mode === "versionchange" ? this.db._rec.stores.has(name) : this._names.includes(name);
      if (!inScope) throw idbErr("NotFoundError", "no object store named " + name + " in this transaction");
      return new IDBObjectStore(this, name);
    }
    abort() {
      if (this._done) throw idbErr("InvalidStateError", "the transaction has finished");
      this._abort(null);
    }
    commit() {
      if (this._done) throw idbErr("InvalidStateError", "the transaction has finished");
    }
    _request(source, op) {
      if (this._done) throw idbErr("TransactionInactiveError", "the transaction has finished");
      const req = new IDBRequest(source, this);
      this._queue.push({ req, op });
      this._kick();
      return req;
    }
    _again(req, op) {
      req.readyState = "pending";
      this._queue.push({ req, op });
      this._kick();
    }
    _kick() {
      if (this._stepping || this._done) return;
      this._stepping = true;
      Promise.resolve().then(() => this._step());
    }
    _step() {
      this._stepping = false;
      if (this._done) return;
      const next = this._queue.shift();
      if (!next) {
        if (!this._settling) {
          this._settling = true;
          addTimer(() => this._settle(), 0, false, []);
        }
        return;
      }
      const { req, op } = next;
      let result;
      try {
        result = op();
      } catch (e) {
        req.readyState = "done";
        req.result = undefined;
        req.error = e instanceof DOMException ? e : idbErr("UnknownError", String(e));
        const ev = idbFire(req, "error", new Ev("error", { bubbles: true, cancelable: true }), [req, this, this.db]);
        if (!ev.defaultPrevented && !this._done) this._abort(req.error);
        this._kick();
        return;
      }
      req.readyState = "done";
      req.result = result;
      req.error = null;
      idbFire(req, "success");
      this._kick();
    }
    _settle() {
      this._settling = false;
      if (this._done) return;
      if (this._queue.length) { this._kick(); return; }
      if (this.mode !== "readonly") {
        const refused = idbSave();
        if (refused != null) { this._abort(idbErr("QuotaExceededError", String(refused))); return; }
      }
      this._done = true;
      this.db._txs.delete(this);
      idbFire(this, "complete");
      if (this._finished) this._finished(true);
    }
    _abort(error) {
      if (this._done) return;
      this._done = true;
      this.db._txs.delete(this);
      const rec = this.db._rec;
      if (this._schema) {
        rec.version = this._schema.version;
        rec.stores = this._schema.stores;
      } else if (this._snap) {
        for (const [name, s] of this._snap) {
          const store = rec.stores.get(name);
          if (store) { store.records = s.records; store.current = s.current; }
        }
      }
      // Another transaction's commit may have saved this one's changes meanwhile: save the set
      // as it now is (it only shrinks back, so the quotas cannot refuse it).
      if (this.mode !== "readonly") idbSave();
      this.error = error;
      for (const { req } of this._queue.splice(0)) {
        req.readyState = "done";
        req.error = idbErr("AbortError", "the transaction was aborted");
        idbFire(req, "error", new Ev("error", { bubbles: false, cancelable: true }));
      }
      idbFire(this, "abort", new Ev("abort", { bubbles: true, cancelable: false }), [this, this.db]);
      if (this._finished) this._finished(false);
    }
  }
  // What a cursor or a read walks: a store's records, or an index's entries, as { k, pk, v }.
  const storeEntries = (s) => s.records.map((r) => ({ k: r.k, pk: r.k, v: r.v }));
  class IDBCursor {
    constructor(source, req, range, direction, withValue) {
      this.source = source;
      this.request = req;
      this.direction = direction;
      this.key = undefined;
      this.primaryKey = undefined;
      this._range = range;
      this._withValue = withValue;
    }
    // Moves to the next entry in the cursor's direction past where it is (at or past `target` when
    // given); answers whether there is one.
    _move(target) {
      const entries = this.source._entries().filter((e) => inRange(this._range, e.k));
      const forward = this.direction === "next" || this.direction === "nextunique";
      const unique = this.direction.endsWith("unique");
      const started = this.key !== undefined;
      let pick = null;
      if (forward) {
        pick = entries.find((e) => {
          if (target !== undefined && idbCmp(e.k, target) < 0) return false;
          if (!started) return true;
          const c = idbCmp(e.k, this.key);
          return unique ? c > 0 : c > 0 || (c === 0 && idbCmp(e.pk, this.primaryKey) > 0);
        }) || null;
      } else {
        for (let i = entries.length - 1; i >= 0; i--) {
          const e = entries[i];
          if (target !== undefined && idbCmp(e.k, target) > 0) continue;
          if (started) {
            const c = idbCmp(e.k, this.key);
            if (unique ? c >= 0 : c > 0 || (c === 0 && idbCmp(e.pk, this.primaryKey) >= 0)) continue;
          }
          pick = e;
          if (unique) {
            // The first (lowest record key) entry of that index key, as `prevunique` gives.
            while (i > 0 && idbCmp(entries[i - 1].k, e.k) === 0) pick = entries[--i];
          }
          break;
        }
      }
      if (!pick) {
        this.key = this.primaryKey = undefined;
        this.value = undefined;
        return null;
      }
      this.key = copyKey(pick.k);
      this.primaryKey = copyKey(pick.pk);
      if (this._withValue) this.value = idbClone(pick.v);
      return this;
    }
    _tx() { return this.source._txn; }
    continue(key) {
      const target = key === undefined ? undefined : keyOf(key);
      if (this.request.readyState === "pending") throw idbErr("InvalidStateError", "the cursor is already moving");
      this._tx()._again(this.request, () => this._move(target));
    }
    advance(count) {
      count = Math.floor(Number(count));
      if (!(count > 0)) throw new TypeError("advance needs a count above 0");
      this._tx()._again(this.request, () => {
        let at = this;
        for (let i = 0; i < count && at; i++) at = this._move(undefined);
        return at;
      });
    }
    continuePrimaryKey(key, primaryKey) {
      const k = keyOf(key);
      const pk = keyOf(primaryKey);
      this._tx()._again(this.request, () => {
        let at = this._move(k);
        while (at && idbCmp(at.key, k) === 0 && idbCmp(at.primaryKey, pk) < 0) at = this._move(undefined);
        return at;
      });
    }
    _store() { return this.source instanceof IDBIndex ? this.source.objectStore : this.source; }
    update(value) {
      const store = this._store();
      const s = store._data();
      return store._write(value, s.keyPath === null ? this.primaryKey : undefined, false, this.primaryKey);
    }
    delete() { return this._store().delete(this.primaryKey); }
  }
  class IDBCursorWithValue extends IDBCursor {}
  const openCursor = (source, query, direction, withValue) => {
    const range = toRange(query, false);
    direction = direction === undefined ? "next" : String(direction);
    if (!["next", "nextunique", "prev", "prevunique"].includes(direction)) throw new TypeError("bad cursor direction");
    const tx = source._txn;
    let cursor = null;
    const req = tx._request(source, () => cursor._move(undefined));
    cursor = withValue ? new IDBCursorWithValue(source, req, range, direction, true) : new IDBCursor(source, req, range, direction, false);
    return req;
  };
  // The reads a store and an index share, over `_entries()`.
  const reads = {
    get(q) { const r = toRange(q, true); return this._txn._request(this, () => { const e = this._entries().find((x) => inRange(r, x.k)); return e ? idbClone(e.v) : undefined; }); },
    getKey(q) { const r = toRange(q, true); return this._txn._request(this, () => { const e = this._entries().find((x) => inRange(r, x.k)); return e ? copyKey(e.pk) : undefined; }); },
    getAll(q, count) { const r = toRange(q, false); return this._txn._request(this, () => this._entries().filter((x) => inRange(r, x.k)).slice(0, count > 0 ? count : undefined).map((x) => idbClone(x.v))); },
    getAllKeys(q, count) { const r = toRange(q, false); return this._txn._request(this, () => this._entries().filter((x) => inRange(r, x.k)).slice(0, count > 0 ? count : undefined).map((x) => copyKey(x.pk))); },
    count(q) { const r = toRange(q, false); return this._txn._request(this, () => this._entries().filter((x) => inRange(r, x.k)).length); },
    openCursor(q, direction) { return openCursor(this, q, direction, true); },
    openKeyCursor(q, direction) { return openCursor(this, q, direction, false); },
  };
  class IDBObjectStore {
    constructor(tx, name) {
      this.transaction = tx;
      this._txn = tx;
      this._name = name;
    }
    _data() {
      const s = this._txn.db._rec.stores.get(this._name);
      if (!s) throw idbErr("InvalidStateError", "the object store was deleted");
      return s;
    }
    _entries() { return storeEntries(this._data()); }
    get name() { return this._name; }
    get keyPath() { const p = this._data().keyPath; return Array.isArray(p) ? p.slice() : p; }
    get autoIncrement() { return this._data().autoIncrement; }
    get indexNames() { return strList(this._data().indexes.keys()); }
    _writable() {
      if (this._txn.mode === "readonly") throw idbErr("ReadOnlyError", "the transaction is read-only");
    }
    // A put or add: the value is copied now, its key taken from the key path, the argument or the key
    // generator, and the write runs in its turn in the transaction.
    _write(value, key, noOverwrite, mustBe) {
      this._writable();
      const s = this._data();
      const v = idbClone(value);
      let k;
      if (s.keyPath !== null) {
        if (key !== undefined) throw idbErr("DataError", "a store with a key path takes no key argument");
        const found = extract(v, s.keyPath);
        if (found !== undefined) k = keyOf(found);
        else if (!s.autoIncrement) throw idbErr("DataError", "the value has no key at the store's key path");
      } else if (key !== undefined) {
        k = keyOf(key);
      } else if (!s.autoIncrement) {
        throw idbErr("DataError", "a store with no key path or generator needs a key");
      }
      if (mustBe !== undefined && (k === undefined || idbCmp(k, mustBe) !== 0)) {
        throw idbErr("DataError", "a cursor update cannot change the record's key");
      }
      return this._txn._request(this, () => {
        const store = this._data();
        let key2 = k;
        if (key2 === undefined) {
          if (store.current > 9007199254740992) throw idbErr("ConstraintError", "the key generator is spent");
          key2 = store.current++;
          if (store.keyPath !== null) inject(v, store.keyPath, key2);
        } else if (store.autoIncrement && typeof key2 === "number" && key2 >= store.current) {
          store.current = Math.floor(key2) + 1;
        }
        const at = locate(store.records, key2);
        if (at.found && noOverwrite) throw idbErr("ConstraintError", "a record with this key already exists");
        for (const idx of store.indexes.values()) {
          if (!idx.unique) continue;
          for (const ik of indexKeys(idx, v)) {
            const clash = store.records.some((r) => idbCmp(r.k, key2) !== 0 && indexKeys(idx, r.v).some((x) => idbCmp(x, ik) === 0));
            if (clash) throw idbErr("ConstraintError", "the unique index " + idx.name + " already holds this key");
          }
        }
        const record = { k: copyKey(key2), v };
        if (at.found) store.records[at.i] = record; else store.records.splice(at.i, 0, record);
        return copyKey(key2);
      });
    }
    put(value, key) { return this._write(value, key, false, undefined); }
    add(value, key) { return this._write(value, key, true, undefined); }
    delete(q) {
      this._writable();
      const r = toRange(q, true);
      return this._txn._request(this, () => {
        const store = this._data();
        store.records = store.records.filter((x) => !inRange(r, x.k));
        return undefined;
      });
    }
    clear() {
      this._writable();
      return this._txn._request(this, () => { this._data().records = []; return undefined; });
    }
    index(name) {
      const idx = this._data().indexes.get(String(name));
      if (!idx) throw idbErr("NotFoundError", "no index named " + name);
      return new IDBIndex(this, idx.name);
    }
    _upgrading() {
      if (this._txn.mode !== "versionchange" || this._txn._done) {
        throw idbErr("InvalidStateError", "indexes change only in an upgrade");
      }
    }
    createIndex(name, keyPath, options) {
      this._upgrading();
      name = String(name);
      const s = this._data();
      if (s.indexes.has(name)) throw idbErr("ConstraintError", "an index named " + name + " exists");
      const path = checkPath(keyPath);
      if (path === null) throw idbErr("SyntaxError", "an index needs a key path");
      const o = options || {};
      if (o.multiEntry && Array.isArray(path)) throw idbErr("InvalidAccessError", "a multi-entry index takes one key path");
      s.indexes.set(name, { name, keyPath: path, unique: !!o.unique, multiEntry: !!o.multiEntry });
      return new IDBIndex(this, name);
    }
    deleteIndex(name) {
      this._upgrading();
      if (!this._data().indexes.delete(String(name))) throw idbErr("NotFoundError", "no index named " + name);
    }
  }
  Object.assign(IDBObjectStore.prototype, reads);
  class IDBIndex {
    constructor(store, name) {
      this.objectStore = store;
      this._txn = store._txn;
      this._name = name;
    }
    _def() {
      const idx = this.objectStore._data().indexes.get(this._name);
      if (!idx) throw idbErr("InvalidStateError", "the index was deleted");
      return idx;
    }
    _entries() { return indexEntries(this.objectStore._data(), this._def()); }
    get name() { return this._name; }
    get keyPath() { const p = this._def().keyPath; return Array.isArray(p) ? p.slice() : p; }
    get unique() { return this._def().unique; }
    get multiEntry() { return this._def().multiEntry; }
  }
  Object.assign(IDBIndex.prototype, reads);
  class IDBDatabase extends EventTarget {
    constructor(rec) {
      super();
      this._rec = rec;
      this._txs = new Set();
      this._closed = false;
      this._upgrade = null;
      this.onversionchange = this.onclose = this.onabort = this.onerror = null;
    }
    get name() { return this._rec.name; }
    get version() { return this._rec.version; }
    get objectStoreNames() { return strList(this._rec.stores.keys()); }
    createObjectStore(name, options) {
      const up = this._upgrade;
      if (!up || up._done) throw idbErr("InvalidStateError", "stores change only in an upgrade");
      name = String(name);
      if (this._rec.stores.has(name)) throw idbErr("ConstraintError", "an object store named " + name + " exists");
      const o = options || {};
      const keyPath = checkPath(o.keyPath);
      const autoIncrement = !!o.autoIncrement;
      if (autoIncrement && (keyPath === "" || Array.isArray(keyPath))) {
        throw idbErr("InvalidAccessError", "a key generator needs a single, non-empty key path");
      }
      this._rec.stores.set(name, { name, keyPath, autoIncrement, current: 1, records: [], indexes: new Map() });
      return new IDBObjectStore(up, name);
    }
    deleteObjectStore(name) {
      const up = this._upgrade;
      if (!up || up._done) throw idbErr("InvalidStateError", "stores change only in an upgrade");
      if (!this._rec.stores.delete(String(name))) throw idbErr("NotFoundError", "no object store named " + name);
    }
    transaction(names, mode, _options) {
      if (this._closed) throw idbErr("InvalidStateError", "the database connection is closed");
      if (this._upgrade && !this._upgrade._done) throw idbErr("InvalidStateError", "an upgrade is running");
      const list = [...new Set(typeof names === "string" ? [names] : Array.from(names, String))];
      if (!list.length) throw idbErr("InvalidAccessError", "a transaction needs at least one store");
      for (const name of list) if (!this._rec.stores.has(name)) throw idbErr("NotFoundError", "no object store named " + name);
      mode = mode === undefined ? "readonly" : String(mode);
      if (mode !== "readonly" && mode !== "readwrite") throw new TypeError("a transaction is readonly or readwrite");
      return new IDBTransaction(this, list, mode);
    }
    close() {
      this._closed = true;
      this._rec.conns.delete(this);
    }
  }
  // Every database this document opened, by name.
  // bounded: the page's JS heap (MEMORY_LIMIT) holds them; nothing outlives the document.
  const IDB_DATABASES = new Map();
  // --- indexedDB on disk (D378): the site's databases are read from its file once, at the first use of
  // `indexedDB` in this document, and the whole set is handed to the native after each committed
  // write; a save the native refuses (the site's or the total quota) aborts that transaction with a
  // `QuotaExceededError`. Values keep their kinds through a tagged JSON form: dates, regular
  // expressions, binary data, maps, sets, blobs and files, `undefined`, NaN, the infinities and -0,
  // and objects reached twice (cycles included).
  const TYPED_ARRAYS = { Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array, Int32Array, Uint32Array,
    Float32Array, Float64Array, BigInt64Array, BigUint64Array, DataView };
  const bytesB64 = (bytes) => btoa(packedBytes(bytes));
  const b64Bytes = (s) => {
    const bin = atob(s);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  };
  const idbEncode = (v, seen) => {
    if (v === undefined) return { $: "u" };
    if (typeof v === "number") return Number.isFinite(v) && !Object.is(v, -0) ? v : { $: "n", v: Object.is(v, -0) ? "-0" : String(v) };
    if (v === null || typeof v === "string" || typeof v === "boolean") return v;
    if (typeof v === "bigint") return { $: "bi", v: String(v) };
    if (typeof v !== "object") return { $: "u" };
    if (seen.has(v)) return { $: "ref", i: seen.get(v) };
    const i = seen.size;
    seen.set(v, i);
    if (v instanceof Date) return { $: "d", i, v: v.getTime() };
    if (v instanceof RegExp) return { $: "re", i, s: v.source, f: v.flags };
    if (v instanceof ArrayBuffer) return { $: "ab", i, b: bytesB64(new Uint8Array(v)) };
    if (ArrayBuffer.isView(v)) {
      const name = Object.keys(TYPED_ARRAYS).find((k) => v instanceof TYPED_ARRAYS[k]) || "Uint8Array";
      return { $: "ta", i, t: name, b: bytesB64(new Uint8Array(v.buffer, v.byteOffset, v.byteLength)) };
    }
    if (v instanceof Map) return { $: "m", i, e: [...v].map(([k, x]) => [idbEncode(k, seen), idbEncode(x, seen)]) };
    if (v instanceof Set) return { $: "s", i, e: [...v].map((x) => idbEncode(x, seen)) };
    if (v instanceof File) return { $: "f", i, n: v.name, t: v.type, l: v.lastModified, b: bytesB64(blobOf(v)) };
    if (v instanceof Blob) return { $: "bl", i, t: v.type, b: bytesB64(blobOf(v)) };
    if (Array.isArray(v)) return { $: "a", i, e: v.map((x) => idbEncode(x, seen)) };
    const p = {};
    for (const k of Object.keys(v)) p[k] = idbEncode(v[k], seen);
    return { $: "o", i, p };
  };
  const idbDecode = (e, refs) => {
    if (e === null || typeof e !== "object") return e;
    const keep = (x) => { refs[e.i] = x; return x; };
    switch (e.$) {
      case "u": return undefined;
      case "n": return Number(e.v);
      case "bi": return BigInt(e.v);
      case "ref": return refs[e.i];
      case "d": return keep(new Date(e.v));
      case "re": return keep(new RegExp(e.s, e.f));
      case "ab": return keep(b64Bytes(e.b).buffer);
      case "ta": {
        const C = TYPED_ARRAYS[e.t] || Uint8Array;
        return keep(new C(b64Bytes(e.b).buffer));
      }
      case "m": {
        const m = keep(new Map());
        for (const [k, x] of e.e) m.set(idbDecode(k, refs), idbDecode(x, refs));
        return m;
      }
      case "s": {
        const s = keep(new Set());
        for (const x of e.e) s.add(idbDecode(x, refs));
        return s;
      }
      case "f": return keep(new File([b64Bytes(e.b)], e.n, { type: e.t, lastModified: e.l }));
      case "bl": return keep(new Blob([b64Bytes(e.b)], { type: e.t }));
      case "a": {
        const a = keep([]);
        for (const x of e.e) a.push(idbDecode(x, refs));
        return a;
      }
      case "o": {
        const o = keep({});
        for (const k of Object.keys(e.p)) o[k] = idbDecode(e.p[k], refs);
        return o;
      }
      default: return undefined;
    }
  };
  let idbLoaded = false;
  const idbLoad = () => {
    if (idbLoaded) return;
    idbLoaded = true;
    const text = n.idbLoad();
    if (!text) return;
    let saved;
    try { saved = JSON.parse(text); } catch (_) { return; }
    for (const d of saved.dbs || []) {
      const stores = new Map();
      for (const s of d.stores) {
        stores.set(s.name, {
          name: s.name, keyPath: s.keyPath, autoIncrement: s.autoIncrement, current: s.current,
          indexes: new Map(s.indexes.map((x) => [x.name, x])),
          records: s.records.map(([k, v]) => ({ k: idbDecode(k, []), v: idbDecode(v, []) })),
        });
      }
      IDB_DATABASES.set(d.name, { name: d.name, version: d.version, stores, conns: new Set() });
    }
  };
  // The whole set as the file's text ("" for none); answers the native's refusal, or null.
  const idbSave = () => {
    const dbs = [...IDB_DATABASES.values()].map((r) => ({
      name: r.name,
      version: r.version,
      stores: [...r.stores.values()].map((s) => ({
        name: s.name, keyPath: s.keyPath, autoIncrement: s.autoIncrement, current: s.current,
        indexes: [...s.indexes.values()],
        records: s.records.map((x) => [idbEncode(x.k, new Map()), idbEncode(x.v, new Map())]),
      })),
    }));
    return n.idbSave(dbs.length ? JSON.stringify({ v: 1, dbs }) : "");
  };
  // Tells the other open connections of `rec` that its version is changing; one that does not close
  // is not waited for (no `blocked`).
  const versionChange = (rec, oldVersion, newVersion, except) => {
    for (const db of [...rec.conns]) {
      if (db === except || db._closed) continue;
      idbFire(db, "versionchange", new IDBVersionChangeEvent("versionchange", { oldVersion, newVersion }));
    }
  };
  class IDBFactory {
    open(name, version) {
      name = String(name);
      if (version !== undefined) {
        version = Number(version);
        if (!Number.isInteger(version) || version < 1) throw new TypeError("a version is a whole number from 1");
      }
      const req = new IDBOpenDBRequest();
      addTimer(() => {
        idbLoad();
        let rec = IDB_DATABASES.get(name);
        const fresh = !rec;
        if (rec && version !== undefined && version < rec.version) {
          req.readyState = "done";
          req.error = idbErr("VersionError", "the database is at version " + rec.version);
          idbFire(req, "error", new Ev("error", { bubbles: true, cancelable: true }));
          return;
        }
        if (!rec) {
          rec = { name, version: 0, stores: new Map(), conns: new Set() };
          IDB_DATABASES.set(name, rec);
        }
        const want = version === undefined ? Math.max(rec.version, 1) : version;
        const db = new IDBDatabase(rec);
        rec.conns.add(db);
        if (want === rec.version) {
          req.readyState = "done";
          req.result = db;
          idbFire(req, "success");
          return;
        }
        const oldVersion = rec.version;
        versionChange(rec, oldVersion, want, db);
        const tx = new IDBTransaction(db, [], "versionchange");
        rec.version = want;
        db._upgrade = tx;
        req.transaction = tx;
        req.readyState = "done";
        req.result = db;
        tx._finished = (ok) => {
          db._upgrade = null;
          req.transaction = null;
          if (ok) { idbFire(req, "success"); return; }
          db.close();
          if (fresh) IDB_DATABASES.delete(name);
          req.result = undefined;
          req.error = idbErr("AbortError", "the upgrade was aborted");
          idbFire(req, "error", new Ev("error", { bubbles: true, cancelable: true }));
        };
        idbFire(req, "upgradeneeded", new IDBVersionChangeEvent("upgradeneeded", { oldVersion, newVersion: want }));
      }, 0, false, []);
      return req;
    }
    deleteDatabase(name) {
      name = String(name);
      const req = new IDBOpenDBRequest();
      addTimer(() => {
        idbLoad();
        const rec = IDB_DATABASES.get(name);
        const oldVersion = rec ? rec.version : 0;
        if (rec) {
          versionChange(rec, oldVersion, null, null);
          for (const db of rec.conns) db._closed = true;
          IDB_DATABASES.delete(name);
          idbSave();
        }
        req.readyState = "done";
        idbFire(req, "success", new IDBVersionChangeEvent("success", { oldVersion, newVersion: null }));
      }, 0, false, []);
      return req;
    }
    databases() {
      idbLoad();
      return Promise.resolve([...IDB_DATABASES.values()].map((r) => ({ name: r.name, version: r.version })));
    }
    cmp(a, b) { return idbCmp(keyOf(a), keyOf(b)); }
  }
  g.indexedDB = new IDBFactory();
  Object.assign(g, {
    IDBFactory, IDBDatabase, IDBTransaction, IDBObjectStore, IDBIndex, IDBCursor, IDBCursorWithValue,
    IDBKeyRange, IDBRequest, IDBOpenDBRequest, IDBVersionChangeEvent,
  });
  // --- <canvas> 2D drawing (D376): the context keeps its state here and builds paths in device
  // coordinates (each point through the transform of its time, as the spec says); the natives draw into
  // the canvas's bitmap, which the engine puts on the element as its image after each call into JS.
  // Text is measured roughly and not drawn; patterns, shadows and filters are not drawn either.
  const NAMED_COLORS = Object.create(null);
  ("aliceblue:f0f8ff antiquewhite:faebd7 aqua:00ffff aquamarine:7fffd4 azure:f0ffff beige:f5f5dc bisque:ffe4c4 " +
   "black:000000 blanchedalmond:ffebcd blue:0000ff blueviolet:8a2be2 brown:a52a2a burlywood:deb887 cadetblue:5f9ea0 " +
   "chartreuse:7fff00 chocolate:d2691e coral:ff7f50 cornflowerblue:6495ed cornsilk:fff8dc crimson:dc143c cyan:00ffff " +
   "darkblue:00008b darkcyan:008b8b darkgoldenrod:b8860b darkgray:a9a9a9 darkgreen:006400 darkgrey:a9a9a9 " +
   "darkkhaki:bdb76b darkmagenta:8b008b darkolivegreen:556b2f darkorange:ff8c00 darkorchid:9932cc darkred:8b0000 " +
   "darksalmon:e9967a darkseagreen:8fbc8f darkslateblue:483d8b darkslategray:2f4f4f darkslategrey:2f4f4f " +
   "darkturquoise:00ced1 darkviolet:9400d3 deeppink:ff1493 deepskyblue:00bfff dimgray:696969 dimgrey:696969 " +
   "dodgerblue:1e90ff firebrick:b22222 floralwhite:fffaf0 forestgreen:228b22 fuchsia:ff00ff gainsboro:dcdcdc " +
   "ghostwhite:f8f8ff gold:ffd700 goldenrod:daa520 gray:808080 green:008000 greenyellow:adff2f grey:808080 " +
   "honeydew:f0fff0 hotpink:ff69b4 indianred:cd5c5c indigo:4b0082 ivory:fffff0 khaki:f0e68c lavender:e6e6fa " +
   "lavenderblush:fff0f5 lawngreen:7cfc00 lemonchiffon:fffacd lightblue:add8e6 lightcoral:f08080 lightcyan:e0ffff " +
   "lightgoldenrodyellow:fafad2 lightgray:d3d3d3 lightgreen:90ee90 lightgrey:d3d3d3 lightpink:ffb6c1 " +
   "lightsalmon:ffa07a lightseagreen:20b2aa lightskyblue:87cefa lightslategray:778899 lightslategrey:778899 " +
   "lightsteelblue:b0c4de lightyellow:ffffe0 lime:00ff00 limegreen:32cd32 linen:faf0e6 magenta:ff00ff maroon:800000 " +
   "mediumaquamarine:66cdaa mediumblue:0000cd mediumorchid:ba55d3 mediumpurple:9370db mediumseagreen:3cb371 " +
   "mediumslateblue:7b68ee mediumspringgreen:00fa9a mediumturquoise:48d1cc mediumvioletred:c71585 " +
   "midnightblue:191970 mintcream:f5fffa mistyrose:ffe4e1 moccasin:ffe4b5 navajowhite:ffdead navy:000080 " +
   "oldlace:fdf5e6 olive:808000 olivedrab:6b8e23 orange:ffa500 orangered:ff4500 orchid:da70d6 palegoldenrod:eee8aa " +
   "palegreen:98fb98 paleturquoise:afeeee palevioletred:db7093 papayawhip:ffefd5 peachpuff:ffdab9 peru:cd853f " +
   "pink:ffc0cb plum:dda0dd powderblue:b0e0e6 purple:800080 rebeccapurple:663399 red:ff0000 rosybrown:bc8f8f " +
   "royalblue:4169e1 saddlebrown:8b4513 salmon:fa8072 sandybrown:f4a460 seagreen:2e8b57 seashell:fff5ee " +
   "sienna:a0522d silver:c0c0c0 skyblue:87ceeb slateblue:6a5acd slategray:708090 slategrey:708090 snow:fffafa " +
   "springgreen:00ff7f steelblue:4682b4 tan:d2b48c teal:008080 thistle:d8bfd8 tomato:ff6347 turquoise:40e0d0 " +
   "violet:ee82ee wheat:f5deb3 white:ffffff whitesmoke:f5f5f5 yellow:ffff00 yellowgreen:9acd32")
    .split(" ").forEach((e) => { const [k, v] = e.split(":"); NAMED_COLORS[k] = v; });
  // A CSS colour as [r, g, b, a] (0–255, 0–1), or null when it does not parse.
  const parseColor = (text) => {
    const s = String(text).trim().toLowerCase();
    if (s === "transparent") return [0, 0, 0, 0];
    const hex = s[0] === "#" ? s.slice(1) : NAMED_COLORS[s];
    if (hex !== undefined) {
      if (!/^[0-9a-f]+$/.test(hex)) return null;
      const h = hex.length <= 4 ? hex.split("").map((c) => c + c).join("") : hex;
      if (h.length !== 6 && h.length !== 8) return null;
      const n2 = (i) => parseInt(h.slice(i, i + 2), 16);
      return [n2(0), n2(2), n2(4), h.length === 8 ? n2(6) / 255 : 1];
    }
    const m = /^(rgba?|hsla?)\(([^)]*)\)$/.exec(s);
    if (!m) return null;
    const parts = m[2].split(/\s*[,/]\s*|\s+/).filter((x) => x !== "");
    if (parts.length < 3 || parts.length > 4) return null;
    const num = (p, scale) => (p.endsWith("%") ? (parseFloat(p) / 100) * scale : parseFloat(p));
    const alpha = parts.length === 4 ? Math.min(1, Math.max(0, num(parts[3], 1))) : 1;
    if (m[1].startsWith("rgb")) {
      const c = parts.slice(0, 3).map((p) => Math.round(Math.min(255, Math.max(0, num(p, 255)))));
      return c.some((x) => Number.isNaN(x)) || Number.isNaN(alpha) ? null : [c[0], c[1], c[2], alpha];
    }
    const hue = (((parseFloat(parts[0]) % 360) + 360) % 360) / 360;
    const sat = Math.min(1, Math.max(0, parseFloat(parts[1]) / 100));
    const lig = Math.min(1, Math.max(0, parseFloat(parts[2]) / 100));
    if ([hue, sat, lig, alpha].some((x) => Number.isNaN(x))) return null;
    const q = lig < 0.5 ? lig * (1 + sat) : lig + sat - lig * sat;
    const p2 = 2 * lig - q;
    const ch = (t) => {
      t = (t + 1) % 1;
      const v = t < 1 / 6 ? p2 + (q - p2) * 6 * t : t < 1 / 2 ? q : t < 2 / 3 ? p2 + (q - p2) * (2 / 3 - t) * 6 : p2;
      return Math.round(v * 255);
    };
    return [ch(hue + 1 / 3), ch(hue), ch(hue - 1 / 3), alpha];
  };
  // How a context reports a colour back: `#rrggbb` when opaque, `rgba(...)` otherwise.
  const serializeColor = (c) => {
    if (c[3] >= 1) return "#" + c.slice(0, 3).map((v) => v.toString(16).padStart(2, "0")).join("");
    return "rgba(" + c[0] + ", " + c[1] + ", " + c[2] + ", " + String(Math.round(c[3] * 1000) / 1000) + ")";
  };
  class CanvasGradient {
    constructor(kind, coords) {
      this._kind = kind;
      this._coords = coords;
      this._stops = [];
    }
    addColorStop(offset, color) {
      offset = Number(offset);
      if (!(offset >= 0 && offset <= 1)) throw new DOMException("the offset is outside 0 to 1", "IndexSizeError");
      const c = parseColor(color);
      if (!c) throw new DOMException("the colour does not parse", "SyntaxError");
      if (this._stops.length < 256) this._stops.push([offset, c]);
    }
  }
  // A pattern tiles another canvas's or a loaded `<img>`'s pixels; the bitmap is read when it is used.
  const REPETITIONS = ["repeat", "repeat-x", "repeat-y", "no-repeat"]; // bounded: a fixed list nothing appends to.
  class CanvasPattern {
    constructor(kind, source, repetition, token) {
      if (token !== NODE_TOKEN) throw new TypeError("Illegal constructor");
      this._kind = kind;
      this._source = source;
      this._rep = repetition;
      this._m = [1, 0, 0, 1, 0, 0];
    }
    setTransform(m) {
      if (m === undefined) { this._m = [1, 0, 0, 1, 0, 0]; return; }
      const t = [m.a ?? 1, m.b ?? 0, m.c ?? 0, m.d ?? 1, m.e ?? 0, m.f ?? 0].map(Number);
      if (fin(...t)) this._m = t;
    }
  }
  // A style as the native's list: a colour, or a gradient with its stops sorted by offset.
  const styleList = (style) => {
    if (style instanceof CanvasGradient) {
      const stops = style._stops.slice().sort((a, b) => a[0] - b[0]);
      if (!stops.length) return [0, 0, 0, 0, 0];
      return [style._kind, ...style._coords, stops.length, ...stops.flatMap(([o, c]) => [o, ...c])];
    }
    if (style instanceof CanvasPattern) return [3, style._kind, style._source, style._rep, ...style._m];
    return [0, ...style];
  };
  // bounded: a fixed list nothing appends to.
  const COMPOSITE = ["source-over", "source-in", "source-out", "source-atop", "destination-over", "destination-in",
    "destination-out", "destination-atop", "lighter", "copy", "xor", "multiply", "screen", "overlay", "darken",
    "lighten", "color-dodge", "color-burn", "hard-light", "soft-light", "difference", "exclusion", "hue",
    "saturation", "color", "luminosity"];
  const CAPS = ["butt", "round", "square"]; // bounded: a fixed list nothing appends to.
  const JOINS = ["miter", "round", "bevel"]; // bounded: a fixed list nothing appends to.
  const fin = (...v) => v.every((x) => Number.isFinite(x));
  // A path: segments as the native's list (0 move, 1 line, 2 quad, 3 cubic, 4 close), each point
  // through `xf` when it is added. A Path2D's `xf` is the identity; a context's is its transform.
  class PathData {
    constructor(xf) {
      this._xf = xf;
      this._seg = [];
      this._open = false;
      this._start = null;
      this._last = null;
    }
    _pt(x, y) { return this._xf(x, y); }
    moveTo(x, y) {
      x = +x; y = +y;
      if (!fin(x, y)) return;
      this._seg.push(0, ...this._pt(x, y));
      this._open = true;
      this._start = this._last = [x, y];
    }
    _ensure(x, y) { if (!this._open) this.moveTo(x, y); }
    lineTo(x, y) {
      x = +x; y = +y;
      if (!fin(x, y)) return;
      if (!this._open) { this.moveTo(x, y); return; }
      this._seg.push(1, ...this._pt(x, y));
      this._last = [x, y];
    }
    quadraticCurveTo(cx, cy, x, y) {
      [cx, cy, x, y] = [cx, cy, x, y].map(Number);
      if (!fin(cx, cy, x, y)) return;
      this._ensure(cx, cy);
      this._seg.push(2, ...this._pt(cx, cy), ...this._pt(x, y));
      this._last = [x, y];
    }
    bezierCurveTo(c1x, c1y, c2x, c2y, x, y) {
      [c1x, c1y, c2x, c2y, x, y] = [c1x, c1y, c2x, c2y, x, y].map(Number);
      if (!fin(c1x, c1y, c2x, c2y, x, y)) return;
      this._ensure(c1x, c1y);
      this._seg.push(3, ...this._pt(c1x, c1y), ...this._pt(c2x, c2y), ...this._pt(x, y));
      this._last = [x, y];
    }
    closePath() {
      if (!this._open) return;
      this._seg.push(4);
      this._last = this._start;
    }
    rect(x, y, w, h) {
      [x, y, w, h] = [x, y, w, h].map(Number);
      if (!fin(x, y, w, h)) return;
      this.moveTo(x, y);
      this.lineTo(x + w, y);
      this.lineTo(x + w, y + h);
      this.lineTo(x, y + h);
      this.closePath();
    }
    roundRect(x, y, w, h, radii) {
      [x, y, w, h] = [x, y, w, h].map(Number);
      if (!fin(x, y, w, h)) return;
      const list = radii === undefined ? [0] : Array.isArray(radii) ? radii : [radii];
      const r = list.map((v) => Math.max(0, Number(typeof v === "object" && v ? v.x : v) || 0));
      const [tl, tr, br, bl] = r.length === 1 ? [r[0], r[0], r[0], r[0]] : r.length === 2 ? [r[0], r[1], r[0], r[1]]
        : r.length === 3 ? [r[0], r[1], r[2], r[1]] : r;
      const k = Math.min(1, Math.abs(w) / Math.max(tl + tr, bl + br, 1e-9), Math.abs(h) / Math.max(tl + bl, tr + br, 1e-9));
      const [a, b, c, d] = [tl * k, tr * k, br * k, bl * k];
      this.moveTo(x + a, y);
      this.lineTo(x + w - b, y);
      if (b) this.arcTo(x + w, y, x + w, y + b, b);
      this.lineTo(x + w, y + h - c);
      if (c) this.arcTo(x + w, y + h, x + w - c, y + h, c);
      this.lineTo(x + d, y + h);
      if (d) this.arcTo(x, y + h, x, y + h - d, d);
      this.lineTo(x, y + a);
      if (a) this.arcTo(x, y, x + a, y, a);
      this.closePath();
    }
    // An ellipse's arc from `a0` to `a1`, as cubic curves of at most a quarter turn each.
    ellipse(cx, cy, rx, ry, rot, a0, a1, ccw) {
      [cx, cy, rx, ry, rot, a0, a1] = [cx, cy, rx, ry, rot, a0, a1].map(Number);
      if (!fin(cx, cy, rx, ry, rot, a0, a1)) return;
      if (rx < 0 || ry < 0) throw new DOMException("a radius is negative", "IndexSizeError");
      const tau = Math.PI * 2;
      let sweep = a1 - a0;
      if (!ccw && sweep >= tau) sweep = tau;
      else if (ccw && sweep <= -tau) sweep = -tau;
      else {
        sweep = ((sweep % tau) + tau) % tau;
        if (ccw && sweep !== 0) sweep -= tau;
        if (!ccw && sweep === 0 && a1 !== a0) sweep = tau;
      }
      const cos = Math.cos(rot);
      const sin = Math.sin(rot);
      const at = (t) => {
        const x = rx * Math.cos(t);
        const y = ry * Math.sin(t);
        return [cx + x * cos - y * sin, cy + x * sin + y * cos];
      };
      const start = at(a0);
      if (this._open) this.lineTo(start[0], start[1]); else this.moveTo(start[0], start[1]);
      const n = Math.max(1, Math.ceil(Math.abs(sweep) / (Math.PI / 2) - 1e-9));
      const step = sweep / n;
      const kappa = (4 / 3) * Math.tan(step / 4);
      for (let i = 0; i < n; i++) {
        const t0 = a0 + i * step;
        const t1 = t0 + step;
        const d = (t) => {
          const x = -rx * Math.sin(t);
          const y = ry * Math.cos(t);
          return [x * cos - y * sin, x * sin + y * cos];
        };
        const p0 = at(t0);
        const p1 = at(t1);
        const d0 = d(t0);
        const d1 = d(t1);
        this.bezierCurveTo(p0[0] + kappa * d0[0], p0[1] + kappa * d0[1], p1[0] - kappa * d1[0], p1[1] - kappa * d1[1], p1[0], p1[1]);
      }
    }
    arc(x, y, r, a0, a1, ccw) {
      if (Number(r) < 0) throw new DOMException("the radius is negative", "IndexSizeError");
      this.ellipse(x, y, r, r, 0, a0, a1, !!ccw);
    }
    arcTo(x1, y1, x2, y2, r) {
      [x1, y1, x2, y2, r] = [x1, y1, x2, y2, r].map(Number);
      if (!fin(x1, y1, x2, y2, r)) return;
      if (r < 0) throw new DOMException("the radius is negative", "IndexSizeError");
      this._ensure(x1, y1);
      const [x0, y0] = this._last;
      const v1 = [x0 - x1, y0 - y1];
      const v2 = [x2 - x1, y2 - y1];
      const l1 = Math.hypot(v1[0], v1[1]);
      const l2 = Math.hypot(v2[0], v2[1]);
      const cross = v1[0] * v2[1] - v1[1] * v2[0];
      if (r === 0 || l1 === 0 || l2 === 0 || Math.abs(cross) < 1e-9) { this.lineTo(x1, y1); return; }
      const angle = Math.acos(Math.max(-1, Math.min(1, (v1[0] * v2[0] + v1[1] * v2[1]) / (l1 * l2))));
      const dist = r / Math.tan(angle / 2);
      const t1 = [x1 + (v1[0] / l1) * dist, y1 + (v1[1] / l1) * dist];
      const t2 = [x1 + (v2[0] / l2) * dist, y1 + (v2[1] / l2) * dist];
      const bis = [v1[0] / l1 + v2[0] / l2, v1[1] / l1 + v2[1] / l2];
      const bl = Math.hypot(bis[0], bis[1]);
      const cd = r / Math.sin(angle / 2);
      const c = [x1 + (bis[0] / bl) * cd, y1 + (bis[1] / bl) * cd];
      const s = Math.atan2(t1[1] - c[1], t1[0] - c[0]);
      const e = Math.atan2(t2[1] - c[1], t2[0] - c[0]);
      this.lineTo(t1[0], t1[1]);
      this.ellipse(c[0], c[1], r, r, 0, s, e, cross > 0);
    }
  }
  // SVG path data for `new Path2D(d)`: M L H V C S Q T A Z, absolute and relative.
  const svgPath = (p, d) => {
    const tokens = String(d).match(/[a-zA-Z]|[-+]?(?:\d*\.\d+|\d+\.?)(?:[eE][-+]?\d+)?/g) || [];
    let i = 0;
    let cmd = "";
    let cx = 0, cy = 0, sx = 0, sy = 0, qx = null, qy = null, kx = null, ky = null;
    const num = () => Number(tokens[i++]);
    while (i < tokens.length) {
      if (/[a-zA-Z]/.test(tokens[i])) cmd = tokens[i++];
      const rel = cmd === cmd.toLowerCase();
      const ox = rel ? cx : 0, oy = rel ? cy : 0;
      const C = cmd.toUpperCase();
      if (C === "Z") { p.closePath(); cx = sx; cy = sy; kx = qx = null; continue; }
      if (i >= tokens.length || /[a-zA-Z]/.test(tokens[i])) { i++; continue; }
      if (C === "M") { cx = ox + num(); cy = oy + num(); sx = cx; sy = cy; p.moveTo(cx, cy); cmd = rel ? "l" : "L"; kx = qx = null; }
      else if (C === "L") { cx = ox + num(); cy = oy + num(); p.lineTo(cx, cy); kx = qx = null; }
      else if (C === "H") { cx = ox + num(); p.lineTo(cx, cy); kx = qx = null; }
      else if (C === "V") { cy = oy + num(); p.lineTo(cx, cy); kx = qx = null; }
      else if (C === "C" || C === "S") {
        let x1, y1;
        if (C === "C") { x1 = ox + num(); y1 = oy + num(); }
        else { x1 = kx === null ? cx : 2 * cx - kx; y1 = ky === null ? cy : 2 * cy - ky; }
        const x2 = ox + num(), y2 = oy + num();
        cx = ox + num(); cy = oy + num();
        p.bezierCurveTo(x1, y1, x2, y2, cx, cy);
        kx = x2; ky = y2; qx = null;
      } else if (C === "Q" || C === "T") {
        let x1, y1;
        if (C === "Q") { x1 = ox + num(); y1 = oy + num(); }
        else { x1 = qx === null ? cx : 2 * cx - qx; y1 = qy === null ? cy : 2 * cy - qy; }
        cx = ox + num(); cy = oy + num();
        p.quadraticCurveTo(x1, y1, cx, cy);
        qx = x1; qy = y1; kx = null;
      } else if (C === "A") {
        let rx = Math.abs(num()), ry = Math.abs(num());
        const phi = (num() * Math.PI) / 180, large = num() !== 0, sweep = num() !== 0;
        const x = ox + num(), y = oy + num();
        if (rx === 0 || ry === 0) { p.lineTo(x, y); }
        else {
          // The SVG arc's endpoint form turned into its centre form (SVG 2, appendix B.2.4).
          const cos = Math.cos(phi), sin = Math.sin(phi);
          const dx = (cx - x) / 2, dy = (cy - y) / 2;
          const x1 = cos * dx + sin * dy, y1 = -sin * dx + cos * dy;
          const lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
          if (lambda > 1) { rx *= Math.sqrt(lambda); ry *= Math.sqrt(lambda); }
          const num2 = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
          const den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
          const k = (large === sweep ? -1 : 1) * Math.sqrt(Math.max(0, num2 / den));
          const cxp = (k * rx * y1) / ry, cyp = (-k * ry * x1) / rx;
          const ccx = cos * cxp - sin * cyp + (cx + x) / 2, ccy = sin * cxp + cos * cyp + (cy + y) / 2;
          const ang = (ux, uy, vx, vy) => Math.atan2(ux * vy - uy * vx, ux * vx + uy * vy);
          const t0 = ang(1, 0, (x1 - cxp) / rx, (y1 - cyp) / ry);
          let dt = ang((x1 - cxp) / rx, (y1 - cyp) / ry, (-x1 - cxp) / rx, (-y1 - cyp) / ry);
          if (!sweep && dt > 0) dt -= 2 * Math.PI;
          if (sweep && dt < 0) dt += 2 * Math.PI;
          p.ellipse(ccx, ccy, rx, ry, phi, t0, t0 + dt, !sweep);
        }
        cx = x; cy = y; kx = qx = null;
      } else { i++; }
    }
  };
  class Path2D {
    constructor(src) {
      this._p = new PathData((x, y) => [x, y]);
      if (src instanceof Path2D) {
        this._p._seg = src._p._seg.slice();
        this._p._open = src._p._open;
        this._p._start = src._p._start;
        this._p._last = src._p._last;
      } else if (typeof src === "string") {
        svgPath(this._p, src);
      }
    }
    addPath(other, m) {
      if (!(other instanceof Path2D)) throw new TypeError("addPath needs a Path2D");
      const t = m ? [m.a ?? 1, m.b ?? 0, m.c ?? 0, m.d ?? 1, m.e ?? 0, m.f ?? 0] : [1, 0, 0, 1, 0, 0];
      this._p._seg.push(...mapSegments(other._p._seg, (x, y) => [t[0] * x + t[2] * y + t[4], t[1] * x + t[3] * y + t[5]]));
    }
  }
  for (const name of ["moveTo", "lineTo", "quadraticCurveTo", "bezierCurveTo", "closePath", "rect", "roundRect", "arc", "arcTo", "ellipse"]) {
    Path2D.prototype[name] = function (...a) { this._p[name](...a); };
  }
  // A segment list with every point mapped through `f`.
  const mapSegments = (seg, f) => {
    const out = [];
    const arity = [2, 2, 4, 6, 0];
    for (let i = 0; i < seg.length;) {
      const op = seg[i];
      out.push(op);
      for (let k = 0; k < arity[op]; k += 2) out.push(...f(seg[i + 1 + k], seg[i + 2 + k]));
      i += 1 + arity[op];
    }
    return out;
  };
  class ImageData {
    constructor(a, b, c) {
      if (a instanceof Uint8ClampedArray) {
        const w = Number(b) >>> 0;
        if (!w || a.length % 4 || (a.length / 4) % w) throw new DOMException("the data does not fit the width", "IndexSizeError");
        const h = c === undefined ? a.length / 4 / w : Number(c) >>> 0;
        if (h * w * 4 !== a.length) throw new DOMException("the data does not fit the size", "IndexSizeError");
        this.width = w; this.height = h; this.data = a;
      } else {
        const w = Number(a) >>> 0;
        const h = Number(b) >>> 0;
        if (!w || !h) throw new DOMException("an image data needs a size", "IndexSizeError");
        if (w * h > 8 * 1024 * 1024) throw new RangeError("the image data is over the canvas size cap");
        this.width = w; this.height = h; this.data = new Uint8ClampedArray(w * h * 4);
      }
      this.colorSpace = "srgb";
    }
  }
  class TextMetrics {}
  // The CSS `font` shorthand as a canvas reads it: [families, size px, weight, italic, how the context
  // reports it back], or null when it does not parse (the context then keeps its font). Relative sizes
  // count from the 10px canvas default.
  const FONT_SIZE_UNITS = { px: 1, pt: 4 / 3, pc: 16, in: 96, cm: 96 / 2.54, mm: 96 / 25.4, q: 96 / 101.6, em: 10, rem: 16, "%": 0.1 };
  const FONT_KEYWORD_SIZES = { "xx-small": 9, "x-small": 10, small: 13, medium: 16, large: 18, "x-large": 24, "xx-large": 32, "xxx-large": 48 };
  const parseFont = (text) => {
    const src = String(text).trim();
    const m = /^((?:(?:normal|italic|oblique|small-caps|bold|bolder|lighter|[1-9]00|ultra-condensed|extra-condensed|condensed|semi-condensed|semi-expanded|expanded|extra-expanded|ultra-expanded)\s+)*)(\d*\.?\d+(?:px|pt|pc|in|cm|mm|q|em|rem|%)|xx-small|x-small|small|medium|large|x-large|xx-large|xxx-large)(?:\s*\/\s*\S+)?\s+(.+)$/i.exec(src);
    if (!m) return null;
    const words = m[1].trim().toLowerCase().split(/\s+/).filter(Boolean);
    const size = m[2].toLowerCase();
    const unit = /[a-z%]+$/.exec(size);
    const px = unit && FONT_SIZE_UNITS[unit[0]] !== undefined ? parseFloat(size) * FONT_SIZE_UNITS[unit[0]] : FONT_KEYWORD_SIZES[size];
    if (!(px >= 0)) return null;
    let weight = 400;
    let italic = 0;
    for (const w of words) {
      if (w === "bold" || w === "bolder") weight = 700;
      else if (w === "lighter") weight = 300;
      else if (/^[1-9]00$/.test(w)) weight = Number(w);
      else if (w === "italic" || w === "oblique") italic = 1;
    }
    const families = m[3].trim();
    if (!families || /[;{}]/.test(families)) return null;
    const shown = [italic ? "italic" : "", weight === 700 ? "bold" : weight !== 400 ? String(weight) : "", px + "px", families]
      .filter(Boolean).join(" ");
    return [families, px, weight, italic, shown];
  };
  const canvasDefaults = () => ({
    fillStyle: [0, 0, 0, 1], strokeStyle: [0, 0, 0, 1], lineWidth: 1, lineCap: "butt", lineJoin: "miter",
    miterLimit: 10, globalAlpha: 1, globalCompositeOperation: "source-over", font: "10px sans-serif",
    fontParts: ["sans-serif", 10, 400, 0],
    textAlign: "start", textBaseline: "alphabetic", direction: "inherit", shadowBlur: 0,
    shadowColor: "rgba(0, 0, 0, 0)", shadowOffsetX: 0, shadowOffsetY: 0, lineDash: [], lineDashOffset: 0,
    imageSmoothingEnabled: true, imageSmoothingQuality: "low", filter: "none", letterSpacing: "0px",
    wordSpacing: "0px", fontKerning: "auto", m: [1, 0, 0, 1, 0, 0],
  });
  const canvasSize = (el, attr, fallback) => {
    const v = el.getAttribute(attr);
    if (v === null || !/^\s*\d+/.test(v)) return fallback;
    const n2 = parseInt(v, 10);
    return n2 >= 0 && n2 <= 0x7fffffff ? n2 : fallback;
  };
  class CanvasRenderingContext2D {
    constructor(canvas, token) {
      if (token !== NODE_TOKEN) throw new TypeError("Illegal constructor");
      this.canvas = canvas;
      this._w = -1;
      this._h = -1;
      this._sync();
    }
    // The bitmap follows the element's width and height: a change (by property or attribute) gives a
    // fresh, transparent bitmap and the default state, as the spec says.
    _sync() {
      const w = canvasSize(this.canvas, "width", 300);
      const h = canvasSize(this.canvas, "height", 150);
      if (w === this._w && h === this._h) return;
      this._w = w;
      this._h = h;
      this._s = canvasDefaults();
      this._stack = [];
      this._path = new PathData((x, y) => this._xf(x, y));
      this._sentShadow = "0,0,0,0,0,0,0";
      n.canvasInit(this.canvas._id, w, h);
    }
    _xf(x, y) {
      const m = this._s.m;
      return [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];
    }
    _opts(alpha) {
      const s = this._s;
      return [alpha === undefined ? s.globalAlpha : alpha, COMPOSITE.indexOf(s.globalCompositeOperation), 0,
        s.lineWidth, CAPS.indexOf(s.lineCap), JOINS.indexOf(s.lineJoin), s.miterLimit, s.lineDashOffset,
        ...s.m, ...(s.lineDash.length % 2 ? s.lineDash.concat(s.lineDash) : s.lineDash)];
    }
    // Tells the native the shadow the next drawing casts, when it changed since the last one sent.
    _shadow() {
      const s = this._s;
      const c = parseColor(s.shadowColor) || [0, 0, 0, 0];
      const list = [...c, s.shadowBlur, s.shadowOffsetX, s.shadowOffsetY];
      const key = list.join(",");
      if (key === this._sentShadow) return;
      this._sentShadow = key;
      n.canvasShadow(this.canvas._id, list);
    }
    _draw(kind, seg, style, rule) {
      this._sync();
      if (kind !== 2) this._shadow();
      const opts = this._opts();
      opts[2] = rule === "evenodd" ? 1 : 0;
      n.canvasPath(this.canvas._id, kind, seg, style === null ? [] : styleList(style), opts);
    }
    // `fill()`, `fill(rule)`, `fill(path)` and `fill(path, rule)`: a Path2D's points go through the
    // transform now.
    _target(a, b) {
      if (a instanceof Path2D) return [mapSegments(a._p._seg, (x, y) => this._xf(x, y)), b];
      return [this._path._seg, a];
    }
    // State: save/restore keep the clip in the native, everything else here.
    save() {
      this._sync();
      if (this._stack.length >= 1024) return;
      this._stack.push(Object.assign({}, this._s, { m: this._s.m.slice(), lineDash: this._s.lineDash.slice() }));
      n.canvasState(this.canvas._id, 0);
    }
    restore() {
      this._sync();
      if (!this._stack.length) return;
      this._s = this._stack.pop();
      n.canvasState(this.canvas._id, 1);
    }
    reset() {
      this._w = -1;
      this._sync();
    }
    isContextLost() { return false; }
    getContextAttributes() { return { alpha: true, colorSpace: "srgb", desynchronized: false, willReadFrequently: false }; }
    // Transforms.
    setTransform(a, b, c, d, e, f) {
      this._sync();
      if (typeof a === "object" && a !== null) ({ a = 1, b = 0, c = 0, d = 1, e = 0, f = 0 } = a);
      else if (a === undefined) [a, b, c, d, e, f] = [1, 0, 0, 1, 0, 0];
      const m = [a, b, c, d, e, f].map(Number);
      if (fin(...m)) this._s.m = m;
    }
    resetTransform() { this.setTransform(1, 0, 0, 1, 0, 0); }
    transform(a, b, c, d, e, f) {
      this._sync();
      const t = [a, b, c, d, e, f].map(Number);
      if (!fin(...t)) return;
      const m = this._s.m;
      this._s.m = [m[0] * t[0] + m[2] * t[1], m[1] * t[0] + m[3] * t[1], m[0] * t[2] + m[2] * t[3],
        m[1] * t[2] + m[3] * t[3], m[0] * t[4] + m[2] * t[5] + m[4], m[1] * t[4] + m[3] * t[5] + m[5]];
    }
    translate(x, y) { this.transform(1, 0, 0, 1, x, y); }
    scale(x, y) { this.transform(x, 0, 0, y, 0, 0); }
    rotate(a) { const c = Math.cos(a), s = Math.sin(a); this.transform(c, s, -s, c, 0, 0); }
    getTransform() {
      this._sync();
      const [a, b, c, d, e, f] = this._s.m;
      const M = g.DOMMatrix;
      return typeof M === "function" ? new M([a, b, c, d, e, f]) : { a, b, c, d, e, f, is2D: true };
    }
    // Rectangles.
    fillRect(x, y, w, h) {
      const p = new PathData((px, py) => this._xf(px, py));
      p.rect(x, y, w, h);
      this._draw(0, p._seg, this._s.fillStyle, "nonzero");
    }
    strokeRect(x, y, w, h) {
      const p = new PathData((px, py) => this._xf(px, py));
      p.rect(x, y, w, h);
      this._draw(1, p._seg, this._s.strokeStyle, "nonzero");
    }
    clearRect(x, y, w, h) {
      this._sync();
      const p = new PathData((px, py) => this._xf(px, py));
      p.rect(x, y, w, h);
      const opts = this._opts(1);
      opts[1] = 100;
      n.canvasPath(this.canvas._id, 0, p._seg, [0, 0, 0, 0, 1], opts);
    }
    // Paths.
    beginPath() { this._sync(); this._path = new PathData((x, y) => this._xf(x, y)); }
    fill(a, b) { const [seg, rule] = this._target(a, b); this._draw(0, seg, this._s.fillStyle, rule); }
    stroke(path) { const [seg] = this._target(path); this._draw(1, seg, this._s.strokeStyle, "nonzero"); }
    clip(a, b) { const [seg, rule] = this._target(a, b); this._draw(2, seg, null, rule); }
    // Hit testing: the point is in the canvas's own coordinates (not through the transform), as the
    // spec says; a Path2D goes through the transform first, like a fill of it.
    isPointInPath(a, b, c, d) {
      this._sync();
      const path = a instanceof Path2D;
      const [x, y, rule] = path ? [b, c, d] : [a, b, c];
      const [seg] = this._target(path ? a : undefined);
      const opts = this._opts();
      opts[2] = rule === "evenodd" ? 1 : 0;
      return n.canvasHit(0, seg, Number(x), Number(y), opts);
    }
    isPointInStroke(a, b, c) {
      this._sync();
      const path = a instanceof Path2D;
      const [x, y] = path ? [b, c] : [a, b];
      const [seg] = this._target(path ? a : undefined);
      return n.canvasHit(1, seg, Number(x), Number(y), this._opts());
    }
    setLineDash(list) {
      const d = Array.from(list, Number);
      if (d.some((x) => !Number.isFinite(x) || x < 0)) return;
      this._sync();
      this._s.lineDash = d;
    }
    getLineDash() { this._sync(); return this._s.lineDash.slice(); }
    // Styles.
    createLinearGradient(x0, y0, x1, y1) {
      const c = [x0, y0, x1, y1].map(Number);
      if (!fin(...c)) throw new TypeError("a gradient's points must be finite");
      return new CanvasGradient(1, c);
    }
    createRadialGradient(x0, y0, r0, x1, y1, r1) {
      const c = [x0, y0, r0, x1, y1, r1].map(Number);
      if (!fin(...c)) throw new TypeError("a gradient's points must be finite");
      if (c[2] < 0 || c[5] < 0) throw new DOMException("a radius is negative", "IndexSizeError");
      return new CanvasGradient(2, c);
    }
    createPattern(src, repetition) {
      const rep = repetition === null || repetition === undefined || repetition === "" ? "repeat" : String(repetition);
      const index = REPETITIONS.indexOf(rep);
      if (index < 0) throw new DOMException("the repetition is not one a pattern takes", "SyntaxError");
      let kind;
      if (src instanceof HTMLCanvasElementClass) {
        if (!src.width || !src.height) throw new DOMException("the canvas has no pixels", "InvalidStateError");
        kind = 0;
      } else if (src instanceof Element && src.tagName === "IMG") kind = 1;
      else throw new TypeError("createPattern takes an image or a canvas");
      return new CanvasPattern(kind, src._id, index, NODE_TOKEN);
    }
    createConicGradient(startAngle, x, y) {
      const c = [startAngle, x, y].map(Number);
      if (!fin(...c)) throw new TypeError("a gradient's start angle and centre must be finite");
      return new CanvasGradient(4, c);
    }
    // Images.
    drawImage(src, ...a) {
      this._sync();
      let kind;
      if (src instanceof HTMLCanvasElementClass) kind = 0;
      else if (src instanceof Element && src.tagName === "IMG") kind = 1;
      else if (src instanceof ImageData) throw new TypeError("drawImage takes an image or a canvas, not image data");
      else return;
      const nums = a.map(Number);
      if (!fin(...nums)) return;
      let rect;
      if (nums.length === 2) rect = [0, 0, -1, -1, nums[0], nums[1], -1, -1];
      else if (nums.length === 4) rect = [0, 0, -1, -1, ...nums];
      else if (nums.length === 8) rect = nums;
      else throw new TypeError("drawImage takes 3, 5 or 9 arguments");
      const s = this._s;
      this._shadow();
      n.canvasImage(this.canvas._id, kind, src._id, rect,
        [s.globalAlpha, COMPOSITE.indexOf(s.globalCompositeOperation), ...s.m, s.imageSmoothingEnabled ? 1 : 0]);
    }
    createImageData(a, b) {
      if (a instanceof ImageData) return new ImageData(a.width, a.height);
      return new ImageData(Math.abs(Math.trunc(Number(a))), Math.abs(Math.trunc(Number(b))));
    }
    getImageData(x, y, w, h) {
      this._sync();
      [x, y, w, h] = [x, y, w, h].map((v) => Math.trunc(Number(v)));
      if (!fin(x, y, w, h)) throw new TypeError("getImageData needs finite numbers");
      if (!w || !h) throw new DOMException("the width and height must not be 0", "IndexSizeError");
      if (w < 0) { x += w; w = -w; }
      if (h < 0) { y += h; h = -h; }
      const buf = n.canvasRead(this.canvas._id, x, y, w, h);
      return new ImageData(new Uint8ClampedArray(buf), w, h);
    }
    putImageData(img, dx, dy) {
      this._sync();
      if (!(img instanceof ImageData)) throw new TypeError("putImageData needs an ImageData");
      [dx, dy] = [dx, dy].map((v) => Math.trunc(Number(v)));
      if (!fin(dx, dy)) return;
      n.canvasWrite(this.canvas._id, dx, dy, img.width, img.height, packedBytes(new Uint8Array(img.data.buffer, img.data.byteOffset, img.data.byteLength)));
    }
    // Text: laid out with the page's own fonts by the same engine as the page's text (the natives),
    // measured from that layout, and drawn as glyph outlines.
    measureText(text) {
      this._sync();
      const f = this._s.fontParts;
      const [width, ascent, descent, inkAscent, inkDescent] = n.canvasMeasure(String(text), f[0], f.slice(1, 4));
      const m = new TextMetrics();
      const align = this._s.textAlign;
      const left = align === "right" || align === "end" ? width : align === "center" ? width / 2 : 0;
      m.width = width;
      m.actualBoundingBoxLeft = left;
      m.actualBoundingBoxRight = width - left;
      m.actualBoundingBoxAscent = inkAscent;
      m.actualBoundingBoxDescent = inkDescent;
      m.fontBoundingBoxAscent = m.emHeightAscent = ascent;
      m.fontBoundingBoxDescent = m.emHeightDescent = descent;
      m.alphabeticBaseline = 0;
      m.hangingBaseline = ascent * 0.8;
      m.ideographicBaseline = -descent;
      return m;
    }
    _text(text, x, y, maxWidth, stroke) {
      this._sync();
      [x, y] = [x, y].map(Number);
      const max = maxWidth === undefined ? -1 : Number(maxWidth);
      if (!fin(x, y) || Number.isNaN(max) || (maxWidth !== undefined && max <= 0)) return;
      const s = this._s;
      const align = { start: 0, left: 0, end: 1, right: 1, center: 2 }[s.textAlign];
      const base = { alphabetic: 0, top: 1, hanging: 2, middle: 3, ideographic: 4, bottom: 4 }[s.textBaseline];
      const f = s.fontParts;
      this._shadow();
      n.canvasText(this.canvas._id, String(text), f[0], [...f.slice(1, 4), x, y, align, base, max, stroke ? 1 : 0],
        styleList(stroke ? s.strokeStyle : s.fillStyle), this._opts());
    }
    fillText(text, x, y, maxWidth) { this._text(text, x, y, maxWidth, false); }
    strokeText(text, x, y, maxWidth) { this._text(text, x, y, maxWidth, true); }
    drawFocusIfNeeded() {}
  }
  const styleProp = (name) => ({
    get() {
      this._sync();
      const v = this._s[name];
      return Array.isArray(v) ? serializeColor(v) : v;
    },
    set(v) {
      this._sync();
      if (v instanceof CanvasGradient || v instanceof CanvasPattern) { this._s[name] = v; return; }
      const c = parseColor(v);
      if (c) this._s[name] = c;
    },
    configurable: true,
    enumerable: true,
  });
  Object.defineProperty(CanvasRenderingContext2D.prototype, "fillStyle", styleProp("fillStyle"));
  Object.defineProperty(CanvasRenderingContext2D.prototype, "strokeStyle", styleProp("strokeStyle"));
  // Plain state, each with the check that keeps a bad value out (the spec ignores it).
  const STATE_CHECKS = {
    lineWidth: (v) => Number.isFinite(v) && v > 0,
    miterLimit: (v) => Number.isFinite(v) && v > 0,
    globalAlpha: (v) => Number.isFinite(v) && v >= 0 && v <= 1,
    lineDashOffset: (v) => Number.isFinite(v),
    shadowBlur: (v) => Number.isFinite(v) && v >= 0,
    shadowOffsetX: (v) => Number.isFinite(v),
    shadowOffsetY: (v) => Number.isFinite(v),
    lineCap: (v) => CAPS.includes(v),
    lineJoin: (v) => JOINS.includes(v),
    globalCompositeOperation: (v) => COMPOSITE.includes(v),
    textAlign: (v) => ["start", "end", "left", "right", "center"].includes(v),
    textBaseline: (v) => ["top", "hanging", "middle", "alphabetic", "ideographic", "bottom"].includes(v),
    direction: (v) => ["ltr", "rtl", "inherit"].includes(v),
    imageSmoothingQuality: (v) => ["low", "medium", "high"].includes(v),
    font: (v) => parseFont(v) !== null,
    shadowColor: (v) => parseColor(v) !== null,
    filter: (v) => typeof v === "string",
    letterSpacing: (v) => typeof v === "string",
    wordSpacing: (v) => typeof v === "string",
    fontKerning: (v) => ["auto", "normal", "none"].includes(v),
    imageSmoothingEnabled: () => true,
  };
  for (const [name, ok] of Object.entries(STATE_CHECKS)) {
    Object.defineProperty(CanvasRenderingContext2D.prototype, name, {
      get() { this._sync(); return this._s[name]; },
      set(v) {
        this._sync();
        const num = typeof canvasDefaults()[name] === "number";
        const value = name === "imageSmoothingEnabled" ? !!v : num ? Number(v) : String(v);
        if (!ok(value)) return;
        this._s[name] = value;
        if (name === "font") {
          this._s.fontParts = parseFont(value);
          this._s.font = this._s.fontParts[4];
        }
      },
      configurable: true,
      enumerable: true,
    });
  }
  for (const name of ["moveTo", "lineTo", "quadraticCurveTo", "bezierCurveTo", "closePath", "rect", "roundRect", "arc", "arcTo", "ellipse"]) {
    CanvasRenderingContext2D.prototype[name] = function (...a) { this._sync(); this._path[name](...a); };
  }
  const HTMLCanvasElementClass = g.HTMLCanvasElement;
  // `getContext("2d")` answers the one context of this canvas; any other kind (WebGL, bitmaprenderer)
  // is not supported and answers null, as a browser does for one it cannot give.
  const canvasContext = (el, type) => {
    if (!(el instanceof HTMLCanvasElementClass) || String(type) !== "2d") return null;
    return (el._ctx2d ??= new CanvasRenderingContext2D(el, NODE_TOKEN));
  };
  for (const [name, fallback] of [["width", 300], ["height", 150]]) {
    Object.defineProperty(HTMLCanvasElementClass.prototype, name, {
      get() { return canvasSize(this, name, fallback); },
      set(v) { this.setAttribute(name, String(Number(v) >>> 0)); if (this._ctx2d) this._ctx2d._sync(); },
      configurable: true,
      enumerable: true,
    });
  }
  Object.assign(HTMLCanvasElementClass.prototype, {
    toDataURL() {
      const ctx = this._ctx2d;
      if (ctx) ctx._sync(); else n.canvasInit(this._id, this.width, this.height);
      return n.canvasPng(this._id);
    },
    toBlob(callback, type) {
      if (typeof callback !== "function") throw new TypeError("toBlob needs a callback");
      const url = this.toDataURL(type);
      const bin = atob(url.slice(url.indexOf(",") + 1));
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      addTimer(() => callback(new Blob([bytes], { type: "image/png" })), 0, false, []);
    },
    captureStream() { throw new DOMException("canvas streams are not supported", "NotSupportedError"); },
    transferControlToOffscreen() { throw new DOMException("offscreen canvases are not supported", "NotSupportedError"); },
  });
  Object.assign(g, { CanvasRenderingContext2D, CanvasGradient, CanvasPattern, Path2D, ImageData, TextMetrics });
})
