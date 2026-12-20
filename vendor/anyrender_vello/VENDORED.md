# anyrender_vello 0.17.0

Copied src/ and Cargo.toml from the crates.io release (MIT OR Apache-2.0).
WindowRenderer::render returns unit. The local window_renderer.rs patch keeps
the first frame error available through present_result() until the view drops.
Remove the patch when upstream exposes frame errors.
