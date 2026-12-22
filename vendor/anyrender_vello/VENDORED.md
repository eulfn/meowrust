# anyrender_vello 0.17.0

Copied src/ and Cargo.toml from the crates.io release (MIT OR Apache-2.0).
WindowRenderer::render returns unit. The local window_renderer.rs patch makes it
report a failed frame through present_result() until the view drops: a failed
draw into the surface texture or a lost device is an error, while a surface that
hands out no texture (occlusion, a resize, a fast Outdated/Lost failure) skips
the frame, as upstream does, and 180 fast failures in a row with no frame
presented between them are reported as an error so a surface that never comes
back cannot leave a blank window that only Ctrl+C closes. Wayland reports no
occlusion; a hidden window keeps asking for frames and its acquire times out
after wgpu's 1 s frame timeout, and that slow failure is not counted (it leaves
the count unchanged), so a hidden animating page does not end the run. Remove
the patch when upstream exposes frame errors.

Second change (A launch does its waiting at once): `VelloWindowRenderer::instance`
gives the caller the renderer's own wgpu instance, `warm_up` makes the device and
the Vello renderer on a thread before there is a window, for `resume` to take, and
only the anti-aliasing method in use is compiled (`AaSupport::all()` upstream).
