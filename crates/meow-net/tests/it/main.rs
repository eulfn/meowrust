//! meow-net's integration tests, all in one binary: each `mod` below was its own `tests/<name>.rs`, so
//! the workspace linked one binary per file — sixteen of them — and now links one. Test names are the
//! module path (`cookies::a_name`), so a name that repeats across files still stands alone.
//!
//! Two files stay their own binaries because they read a global that only holds while they are the
//! only test running: `redirect_proxy.rs` sets the process-wide `http_proxy` before the first agent is
//! built (every request here must not go through it), and `inflight.rs` asserts the process-wide
//! in-flight counter is idle, which another module's request would falsify.

// `tests/common/mod.rs`: the temp-dir guard, one file shared with the other test binaries.
#[path = "../common/mod.rs"]
mod common;

mod cookies;
mod csp_kinds;
mod csp_policy;
mod download;
mod gif_size;
mod hardening;
mod headers;
mod hsts_fetch;
mod http_cache;
mod mixed_cache;
mod mixed_content;
mod net;
mod post;
mod provider;
mod redirects;
mod referrer;
mod strict_snapshot;
