//! What the shell draws over the page itself: a thin loading bar along the top of the window while
//! the active tab's navigation is in flight.
//!
//! blitz-shell hands the window's whole surface to the document, so there is no strip of window the
//! shell owns. [`ChromeRenderer`] wraps the real window renderer and paints after the page in the
//! same frame, over its top edge. The drawing itself is [`paint_chrome`], which takes any
//! [`PaintScene`] so tests can record it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyrender::{
    AntiAliasing, PaintScene, RegisterResourceError, RenderContext, ResourceId, WindowHandle,
    WindowRenderer,
};
use kurbo::{Affine, Rect};
use peniko::{Color, Fill};

/// The bar's height in CSS pixels; the window's scale factor turns it into device pixels.
pub const BAR_HEIGHT: f64 = 3.0;

/// The bar's colour: a plain blue that reads over light and dark pages alike.
const BAR_COLOR: Color = Color::from_rgb8(0x3b, 0x82, 0xf6);

/// How long the bar takes to cover most of its remaining way; it slows as it goes.
const BAR_EASE: f64 = 2.0;

/// The part of the window's width the bar covers after `elapsed`. It starts at a tenth so a load is
/// visible at once, grows fast then slowly, and stays short of the right edge: a full bar would read
/// as "done" while nothing has arrived. The page's own arrival removes it.
pub fn bar_fraction(elapsed: Duration) -> f64 {
    let t = elapsed.as_secs_f64();
    0.1 + 0.85 * (1.0 - (-t / BAR_EASE).exp())
}

/// What the shell's drawing depends on. The shell writes it before a redraw.
#[derive(Debug, Clone, Copy)]
pub struct ChromeState {
    /// When the active tab's navigation started; `None` when nothing is loading.
    pub loading_since: Option<Instant>,
    /// The window's scale factor (device pixels per CSS pixel).
    pub scale: f64,
}

impl Default for ChromeState {
    fn default() -> Self {
        Self {
            loading_since: None,
            scale: 1.0,
        }
    }
}

/// Draw the shell's marks for `state` over a surface `width` device pixels wide, as at `now`.
pub fn paint_chrome<P: PaintScene>(scene: &mut P, state: &ChromeState, width: u32, now: Instant) {
    let Some(since) = state.loading_since else {
        return;
    };
    let scale = if state.scale.is_finite() && state.scale > 0.0 {
        state.scale
    } else {
        1.0
    };
    let right = f64::from(width) * bar_fraction(now.saturating_duration_since(since));
    scene.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        BAR_COLOR,
        None,
        &Rect::new(0.0, 0.0, right, BAR_HEIGHT * scale),
        AntiAliasing::Enabled,
    );
}

/// A window renderer that paints the page through `R`, then the shell's marks over it.
pub struct ChromeRenderer<R> {
    inner: R,
    /// What to draw on the next frame; the shell sets it and asks for a redraw.
    pub state: ChromeState,
    width: u32,
}

impl<R> ChromeRenderer<R> {
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            state: ChromeState::default(),
            width: 0,
        }
    }

    /// The wrapped renderer.
    pub fn inner(&self) -> &R {
        &self.inner
    }
}

impl<R: RenderContext> RenderContext for ChromeRenderer<R> {
    fn try_register_custom_resource(
        &mut self,
        resource: Box<dyn std::any::Any>,
    ) -> Result<ResourceId, RegisterResourceError> {
        self.inner.try_register_custom_resource(resource)
    }

    fn unregister_resource(&mut self, resource_id: ResourceId) {
        self.inner.unregister_resource(resource_id);
    }

    fn renderer_specific_context(&self) -> Option<Box<dyn std::any::Any>> {
        self.inner.renderer_specific_context()
    }
}

impl<R: WindowRenderer + 'static> WindowRenderer for ChromeRenderer<R> {
    type ScenePainter<'a>
        = R::ScenePainter<'a>
    where
        Self: 'a;

    fn resume<F: FnOnce() + 'static>(
        &mut self,
        window: Arc<dyn WindowHandle>,
        width: u32,
        height: u32,
        on_ready: F,
    ) {
        self.width = width;
        self.inner.resume(window, width, height, on_ready);
    }

    fn complete_resume(&mut self) -> bool {
        self.inner.complete_resume()
    }

    fn suspend(&mut self) {
        self.inner.suspend();
    }

    fn is_active(&self) -> bool {
        self.inner.is_active()
    }

    fn is_pending(&self) -> bool {
        self.inner.is_pending()
    }

    fn set_size(&mut self, width: u32, height: u32) {
        self.width = width;
        self.inner.set_size(width, height);
    }

    fn render<F: FnOnce(&mut Self::ScenePainter<'_>)>(&mut self, draw_fn: F) {
        let Self {
            inner,
            state,
            width,
        } = self;
        let now = Instant::now();
        inner.render(|scene| {
            draw_fn(scene);
            paint_chrome(scene, state, *width, now);
        });
    }
}
