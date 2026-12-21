(function (n, g, DOMException) {
  "use strict";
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
    if (s.length % 4 === 0) s = s.replace(/={1,2}$/, "");
    if (s.length % 4 === 1 || /[^A-Za-z0-9+/]/.test(s)) throw invalidChar("atob: the string is not valid base64");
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
  const typedArrayName = Object.getOwnPropertyDescriptor(
    Object.getPrototypeOf(Uint8Array.prototype), Symbol.toStringTag
  ).get;
  const integerArrays = /^(?:Int(?:8|16|32)|Uint(?:8|16|32)|Uint8Clamped|BigInt64|BigUint64)Array$/;
  g.crypto = {
    getRandomValues(array) {
      if (!integerArrays.test(typedArrayName.call(array))) throw new TypeError("crypto.getRandomValues: the argument is not an integer typed array");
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
})
