//! What the shell draws over the page itself: a strip of tabs along the top of the window when it
//! has more than one, and a thin loading bar under it while the active tab's navigation is in flight.
//!
//! blitz-shell hands the window's whole surface to the document, so there is no strip of window the
//! shell owns. [`ChromeRenderer`] wraps the real window renderer and paints after the page in the
//! same frame, over its top edge. The drawing itself is [`paint_frame`], which takes any
//! [`PaintScene`] so tests can record it.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyrender::{
    AntiAliasing, PaintScene, RegisterResourceError, RenderContext, ResourceId, WindowHandle,
    WindowRenderer,
};
use kurbo::{Affine, Rect};
use parley::{FontContext, FontFamily, GenericFamily, LayoutContext, PositionedLayoutItem};
use peniko::{Color, Fill};

/// The bar's height in CSS pixels; the window's scale factor turns it into device pixels.
pub const BAR_HEIGHT: f64 = 3.0;

/// The bar's colour: a plain blue that reads over light and dark pages alike.
const BAR_COLOR: Color = Color::from_rgb8(0x3b, 0x82, 0xf6);

/// The tab strip's height in CSS pixels.
pub const STRIP_HEIGHT: f64 = 22.0;

/// The widest a tab's slot gets, in CSS pixels; a window with few tabs does not stretch them.
pub const MAX_TAB_WIDTH: f64 = 220.0;

/// The space between two slots and around a title, in CSS pixels.
const TAB_GAP: f64 = 1.0;
const TAB_PAD: f64 = 8.0;

/// The titles' size in CSS pixels.
const TAB_FONT: f32 = 12.0;

/// The strip's colours: a mid grey behind the slots, light slots, and white for the active one.
const STRIP_COLOR: Color = Color::from_rgb8(0xb8, 0xbc, 0xc4);
const TAB_COLOR: Color = Color::from_rgb8(0xdd, 0xe0, 0xe5);
const ACTIVE_COLOR: Color = Color::from_rgb8(0xff, 0xff, 0xff);
const TITLE_COLOR: Color = Color::from_rgb8(0x20, 0x22, 0x26);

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

/// The window's tabs as the strip shows them.
#[derive(Debug, Clone, Default)]
pub struct TabStrip {
    /// Each tab's title (or URL), in tab order.
    pub labels: Vec<String>,
    /// The tab on screen.
    pub active: usize,
}

/// A scale factor fit to multiply by: anything not a positive number counts as 1.
fn usable(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

/// How far the strip reaches down from the top, in device pixels: nothing with fewer than two tabs.
pub fn strip_height(strip: &TabStrip, scale: f64) -> f64 {
    if strip.labels.len() < 2 {
        0.0
    } else {
        STRIP_HEIGHT * usable(scale)
    }
}

/// Each tab's slot in device pixels, left to right, across a surface `width` wide. The tabs share the
/// width evenly, none wider than [`MAX_TAB_WIDTH`]; there are none with fewer than two tabs.
pub fn tab_slots(strip: &TabStrip, scale: f64, width: u32) -> Vec<Rect> {
    let height = strip_height(strip, scale);
    if height == 0.0 {
        return Vec::new();
    }
    let scale = usable(scale);
    let count = strip.labels.len() as f64;
    let step = (f64::from(width) / count).min(MAX_TAB_WIDTH * scale);
    let gap = (TAB_GAP * scale).min(step / 2.0);
    (0..strip.labels.len())
        .map(|i| {
            let x0 = i as f64 * step;
            Rect::new(x0, 0.0, x0 + step - gap, height)
        })
        .collect()
}

/// The tab whose slot holds the point (`x`, `y`) in device pixels, if any.
pub fn tab_at(strip: &TabStrip, scale: f64, width: u32, x: f64, y: f64) -> Option<usize> {
    tab_slots(strip, scale, width)
        .iter()
        .position(|slot| slot.contains(kurbo::Point::new(x, y)))
}

/// Draw the loading bar alone, as with no tab strip; see [`paint_frame`].
pub fn paint_chrome<P: PaintScene>(scene: &mut P, state: &ChromeState, width: u32, now: Instant) {
    paint_frame(scene, state, &TabStrip::default(), width, now);
}

/// Draw the shell's marks over a surface `width` device pixels wide, as at `now`: the tab strip when
/// there are two tabs or more, then the loading bar just under it (at the top without a strip).
pub fn paint_frame<P: PaintScene>(
    scene: &mut P,
    state: &ChromeState,
    strip: &TabStrip,
    width: u32,
    now: Instant,
) {
    let scale = usable(state.scale);
    paint_tabs(scene, strip, scale, width);
    let Some(since) = state.loading_since else {
        return;
    };
    let top = strip_height(strip, scale);
    let right = f64::from(width) * bar_fraction(now.saturating_duration_since(since));
    fill(
        scene,
        BAR_COLOR,
        Rect::new(0.0, top, right, top + BAR_HEIGHT * scale),
    );
}

fn fill<P: PaintScene>(scene: &mut P, color: Color, rect: Rect) {
    scene.fill(
        Fill::NonZero,
        Affine::IDENTITY,
        color,
        None,
        &rect,
        AntiAliasing::Enabled,
    );
}

fn paint_tabs<P: PaintScene>(scene: &mut P, strip: &TabStrip, scale: f64, width: u32) {
    let slots = tab_slots(strip, scale, width);
    if slots.is_empty() {
        return;
    }
    let height = strip_height(strip, scale);
    fill(
        scene,
        STRIP_COLOR,
        Rect::new(0.0, 0.0, f64::from(width), height),
    );
    for (i, (slot, label)) in slots.iter().zip(&strip.labels).enumerate() {
        let color = if i == strip.active {
            ACTIVE_COLOR
        } else {
            TAB_COLOR
        };
        fill(scene, color, *slot);
        scene.push_clip_layer(Fill::NonZero, Affine::IDENTITY, slot);
        paint_title(scene, label, *slot, scale);
        scene.pop_layer();
    }
}

thread_local! {
    /// The fonts and shaping scratch the titles are laid out with, built on the first strip.
    static TEXT: RefCell<Option<(FontContext, LayoutContext<[u8; 4]>)>> = const { RefCell::new(None) };
}

/// A title is cut to this many characters before shaping; the slot's clip hides the rest.
const TITLE_CHARS: usize = 80;

/// Shape `label` in the strip's font and draw it on one line, left in `slot`, centred top to bottom.
fn paint_title<P: PaintScene>(scene: &mut P, label: &str, slot: Rect, scale: f64) {
    let text: String = label.chars().take(TITLE_CHARS).collect();
    if text.trim().is_empty() {
        return;
    }
    TEXT.with(|cell| {
        let mut cell = cell.borrow_mut();
        let (fonts, layouts) =
            cell.get_or_insert_with(|| (crate::page_font_ctx(), LayoutContext::new()));
        let mut builder = layouts.ranged_builder(fonts, &text, scale as f32, true);
        builder.push_default(FontFamily::from(GenericFamily::SansSerif));
        builder.push_default(parley::StyleProperty::FontSize(TAB_FONT));
        let mut layout = builder.build(&text);
        layout.break_all_lines(None);
        let left = slot.x0 + TAB_PAD * scale;
        let top = slot.y0 + ((slot.height() - f64::from(layout.height())) / 2.0).max(0.0);
        let at = Affine::translate((left, top));
        for line in layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(glyph_run) = item else {
                    continue;
                };
                let run = glyph_run.run();
                let coords: Vec<i16> = run
                    .normalized_coords()
                    .iter()
                    .map(|coord| coord.to_bits())
                    .collect();
                scene.draw_glyphs(
                    run.font(),
                    run.font_size(),
                    anyrender::GlyphPixelSnap::Hinted,
                    &coords,
                    kurbo::Vec2::default(),
                    Fill::NonZero,
                    TITLE_COLOR,
                    1.0,
                    at,
                    None,
                    glyph_run.positioned_glyphs().map(|glyph| anyrender::Glyph {
                        id: glyph.id as _,
                        x: glyph.x,
                        y: glyph.y,
                    }),
                    AntiAliasing::Enabled,
                );
            }
        }
    });
}

/// A window renderer that paints the page through `R`, then the shell's marks over it.
pub struct ChromeRenderer<R> {
    inner: R,
    /// What to draw on the next frame; the shell sets it and asks for a redraw.
    pub state: ChromeState,
    /// The tabs the strip shows; the shell keeps it current.
    pub tabs: TabStrip,
    width: u32,
}

impl<R> ChromeRenderer<R> {
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            state: ChromeState::default(),
            tabs: TabStrip::default(),
            width: 0,
        }
    }

    /// The wrapped renderer.
    pub fn inner(&self) -> &R {
        &self.inner
    }

    /// The surface width the last frame was sized to, in device pixels.
    pub fn width(&self) -> u32 {
        self.width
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
            tabs,
            width,
        } = self;
        let now = Instant::now();
        inner.render(|scene| {
            draw_fn(scene);
            paint_frame(scene, state, tabs, *width, now);
        });
    }
}
