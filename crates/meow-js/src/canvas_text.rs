//! `<canvas>` text: the string is laid out by parley with the document's own font context (so the
//! page's system and `@font-face` fonts, with fallback for missing glyphs), and each glyph's outline,
//! read with skrifa, becomes part of one path that the canvas fills or strokes.

use std::borrow::Cow;
use std::sync::{Arc, Mutex};

use parley::{
    FontContext, FontFamily, FontStyle, FontWeight, Layout, LayoutContext, PositionedLayoutItem,
    StyleProperty,
};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::types::F2Dot14;
use skrifa::{FontRef, GlyphId, MetadataProvider as _};
use tiny_skia::{Path, PathBuilder};

/// The longest string a canvas lays out in one call: past it the text is cut.
const MAX_CANVAS_TEXT: usize = 4096;
/// The largest font size laid out; a bigger one is drawn at this size.
const MAX_FONT_PX: f32 = 2048.0;

/// What the prelude parsed out of the context's `font`: families (a CSS list), size in px, weight,
/// italic.
pub(crate) struct TextFont<'a> {
    pub(crate) families: &'a str,
    pub(crate) px: f32,
    pub(crate) weight: f32,
    pub(crate) italic: bool,
}

/// One string laid out: its width, the ascent and descent of its fonts, the ink's vertical extent above
/// and below the baseline, and the glyph outlines as one path with the start of the baseline at 0, 0.
pub(crate) struct Shaped {
    pub(crate) width: f32,
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
    pub(crate) ink_ascent: f32,
    pub(crate) ink_descent: f32,
    pub(crate) path: Option<Path>,
}

/// skrifa's outline commands into a tiny-skia path, flipped to y-down and moved to the glyph's place.
struct Pen<'a> {
    pb: &'a mut PathBuilder,
    x: f32,
    y: f32,
}

impl OutlinePen for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.pb.move_to(self.x + x, self.y - y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.pb.line_to(self.x + x, self.y - y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.pb
            .quad_to(self.x + cx, self.y - cy, self.x + x, self.y - y);
    }
    fn curve_to(&mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) {
        self.pb.cubic_to(
            self.x + c1x,
            self.y - c1y,
            self.x + c2x,
            self.y - c2y,
            self.x + x,
            self.y - y,
        );
    }
    fn close(&mut self) {
        self.pb.close();
    }
}

/// Lays `text` out in `font` and, when `outlines` is set, builds its glyph path.
pub(crate) fn shape(
    fonts: &Arc<Mutex<FontContext>>,
    text: &str,
    font: &TextFont<'_>,
    outlines: bool,
) -> Shaped {
    // Line breaks and tabs are spaces in canvas text, as the spec says.
    let text: String = text
        .chars()
        .take(MAX_CANVAS_TEXT)
        .map(|c| {
            if matches!(c, '\n' | '\r' | '\t' | '\u{c}') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let px = font.px.clamp(0.0, MAX_FONT_PX);
    let mut fcx = fonts
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut lcx: LayoutContext<()> = LayoutContext::new();
    let mut builder = lcx.ranged_builder(&mut fcx, &text, 1.0, false);
    builder.push_default(StyleProperty::FontFamily(FontFamily::Source(
        Cow::Borrowed(font.families),
    )));
    builder.push_default(StyleProperty::FontSize(px));
    builder.push_default(StyleProperty::FontWeight(FontWeight::new(
        font.weight.clamp(1.0, 1000.0),
    )));
    if font.italic {
        builder.push_default(StyleProperty::FontStyle(FontStyle::Italic));
    }
    let mut layout: Layout<()> = builder.build(&text);
    drop(fcx);
    layout.break_all_lines(None);
    let mut shaped = Shaped {
        width: layout.width(),
        ascent: px * 0.8,
        descent: px * 0.2,
        ink_ascent: 0.0,
        ink_descent: 0.0,
        path: None,
    };
    let mut pb = PathBuilder::new();
    if let Some(line) = layout.lines().next() {
        let m = line.metrics();
        let baseline = m.baseline;
        shaped.ascent = (baseline - m.content_block_min_coord).max(0.0);
        shaped.descent = (m.content_block_max_coord - baseline).max(0.0);
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(run) = item else {
                continue;
            };
            let r = run.run();
            let data = r.font();
            let Ok(face) = FontRef::from_index(data.data.as_ref(), data.index) else {
                continue;
            };
            let coords: Vec<F2Dot14> = r
                .normalized_coords()
                .iter()
                .map(|c| F2Dot14::from_bits(c.to_bits()))
                .collect();
            let outlines_of = face.outline_glyphs();
            let size = Size::new(r.font_size());
            for g in run.positioned_glyphs() {
                let Some(glyph) = outlines_of.get(GlyphId::new(g.id)) else {
                    continue;
                };
                let mut bounds = Bounds::default();
                if glyph
                    .draw(
                        DrawSettings::unhinted(size, LocationRef::new(&coords)),
                        &mut bounds,
                    )
                    .is_ok()
                    && bounds.any
                {
                    shaped.ink_ascent = shaped.ink_ascent.max(bounds.max_y);
                    shaped.ink_descent = shaped.ink_descent.max(-bounds.min_y);
                }
                if outlines {
                    let mut pen = Pen {
                        pb: &mut pb,
                        x: g.x,
                        y: g.y - baseline,
                    };
                    glyph
                        .draw(
                            DrawSettings::unhinted(size, LocationRef::new(&coords)),
                            &mut pen,
                        )
                        .ok();
                }
            }
        }
    }
    if outlines {
        shaped.path = pb.finish();
    }
    shaped
}

/// A glyph outline's vertical extent, in font units scaled to the size (y up).
#[derive(Default)]
struct Bounds {
    any: bool,
    min_y: f32,
    max_y: f32,
}

impl Bounds {
    fn see(&mut self, y: f32) {
        if self.any {
            self.min_y = self.min_y.min(y);
            self.max_y = self.max_y.max(y);
        } else {
            (self.any, self.min_y, self.max_y) = (true, y, y);
        }
    }
}

impl OutlinePen for Bounds {
    fn move_to(&mut self, _x: f32, y: f32) {
        self.see(y);
    }
    fn line_to(&mut self, _x: f32, y: f32) {
        self.see(y);
    }
    fn quad_to(&mut self, _cx: f32, cy: f32, _x: f32, y: f32) {
        self.see(cy);
        self.see(y);
    }
    fn curve_to(&mut self, _c1x: f32, c1y: f32, _c2x: f32, c2y: f32, _x: f32, y: f32) {
        self.see(c1y);
        self.see(c2y);
        self.see(y);
    }
    fn close(&mut self) {}
}
