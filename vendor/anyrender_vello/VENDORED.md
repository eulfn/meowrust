# anyrender_vello 0.17.0

Copied src/ and Cargo.toml from the crates.io release (MIT OR Apache-2.0).
WindowRenderer::render returns unit. The local window_renderer.rs patch makes it
report a failed frame through present_result() until the view drops: a failed
draw into the surface texture or a lost device is an error, while a surface that
hands out no texture (timeout, occlusion, a resize) skips the frame, as upstream
does, until 180 such frames come in a row with no frame presented between them,
which is then reported as an error so a surface that never comes back cannot
leave a blank window that only Ctrl+C closes. Remove the patch when upstream
exposes frame errors.
