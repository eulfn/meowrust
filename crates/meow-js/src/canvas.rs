//! `<canvas>` 2D drawing: each canvas the page draws on has a premultiplied RGBA bitmap here, drawn
//! with tiny-skia. The prelude builds paths and styles and hands them over as flat number lists; the
//! engine copies a changed bitmap onto the canvas element as its image after each call into JS, and the
//! painter draws that image as it draws an `<img>`'s.

use std::collections::HashMap;
use std::sync::Arc;

use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient,
    Mask, Paint, Path, PathBuilder, Pattern, Pixmap, Point, RadialGradient, Rect, Shader,
    SpreadMode, Stroke, StrokeDash, SweepGradient, Transform,
};

/// The most pixels one canvas may have: 32 MiB of bitmap. A larger canvas has no bitmap and draws
/// nothing, as a browser's canvas past its limit does.
pub(crate) const MAX_CANVAS_PIXELS: u64 = 8 << 20;
/// The most bitmap bytes all of a page's canvases may hold together.
const MAX_CANVAS_BYTES: u64 = 64 << 20;
/// The most canvases a page may draw on.
const MAX_CANVASES: usize = 256;

/// One canvas's bitmap and clip, keyed by its element's node id in [`Canvases`].
struct Canvas {
    width: u32,
    height: u32,
    /// `None` past the caps: the canvas draws nothing.
    pixmap: Option<Pixmap>,
    clip: Option<Mask>,
    /// The clips `save()` kept, for `restore()`.
    saved: Vec<Option<Mask>>,
    /// Changed since its image was last copied onto the element.
    dirty: bool,
    /// The shadow every drawing casts, when the context's shadow is visible.
    shadow: Option<Shadow>,
}

/// A canvas shadow: its colour (straight, 0–1), blur and offset in device pixels.
#[derive(Clone, Copy)]
pub(crate) struct Shadow {
    color: [f32; 4],
    blur: f32,
    dx: f32,
    dy: f32,
}

/// The largest shadow blur drawn; a larger one is drawn at this.
const MAX_SHADOW_BLUR: f32 = 200.0;

/// Draws `draw`'s shadow onto `pixmap`: the drawing goes into a layer of its own, its coverage is
/// blurred (three box passes, close to the spec's Gaussian of half the blur) and filled with the
/// shadow's colour, and that is laid under the clip at the offset.
fn cast(pixmap: &mut Pixmap, clip: Option<&Mask>, shadow: Shadow, draw: impl Fn(&mut Pixmap)) {
    let (w, h) = (pixmap.width(), pixmap.height());
    let Some(mut layer) = Pixmap::new(w, h) else {
        return;
    };
    draw(&mut layer);
    let mut alpha: Vec<f32> = layer
        .pixels()
        .iter()
        .map(|p| f32::from(p.alpha()))
        .collect();
    let sigma = (shadow.blur.min(MAX_SHADOW_BLUR) / 2.0).max(0.0);
    let radius = (sigma * 1.73).round() as usize;
    if radius > 0 {
        let (w, h) = (w as usize, h as usize);
        let mut tmp = vec![0f32; alpha.len()];
        for _ in 0..3 {
            box_blur(&alpha, &mut tmp, w, h, radius, true);
            box_blur(&tmp, &mut alpha, w, h, radius, false);
        }
    }
    let [r, g, b, a] = shadow.color;
    for (p, cover) in layer
        .data_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(&alpha)
    {
        let k = (cover / 255.0).clamp(0.0, 1.0) * a;
        *p = [
            (r * k * 255.0) as u8,
            (g * k * 255.0) as u8,
            (b * k * 255.0) as u8,
            (k * 255.0) as u8,
        ];
    }
    pixmap.draw_pixmap(
        shadow.dx.round() as i32,
        shadow.dy.round() as i32,
        layer.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        Transform::identity(),
        clip,
    );
}

/// One box-blur pass of `radius` across rows (`across`) or down columns.
fn box_blur(src: &[f32], dst: &mut [f32], w: usize, h: usize, radius: usize, across: bool) {
    let (lines, len) = if across { (h, w) } else { (w, h) };
    let at = |line: usize, i: usize| if across { line * w + i } else { i * w + line };
    let span = (2 * radius + 1) as f32;
    for line in 0..lines {
        let mut sum: f32 = (0..=radius.min(len - 1)).map(|i| src[at(line, i)]).sum();
        for i in 0..len {
            dst[at(line, i)] = sum / span;
            if i + radius + 1 < len {
                sum += src[at(line, i + radius + 1)];
            }
            if i >= radius {
                sum -= src[at(line, i - radius)];
            }
        }
    }
}

/// Every canvas a page has drawn on.
#[derive(Default)]
pub(crate) struct Canvases {
    map: HashMap<usize, Canvas>,
    bytes: u64,
    /// Bytes of the clip masks the canvases' saved states hold ([`MAX_SAVED_CLIP_BYTES`]).
    saved_bytes: u64,
}

/// What the clip masks kept by `save()` may hold, over every canvas of the page: each is the
/// canvas's size in bytes, and a page may save up to 1024 times per canvas.
const MAX_SAVED_CLIP_BYTES: u64 = MAX_CANVAS_BYTES;

/// The bytes a saved clip holds.
fn clip_bytes(clip: Option<&Mask>) -> u64 {
    clip.map_or(0, |mask| mask.data().len() as u64)
}

/// The blend modes, in the order of the prelude's `COMPOSITE` list; 100 is `clearRect`'s clear.
fn blend(index: f64) -> BlendMode {
    const MODES: [BlendMode; 26] = [
        BlendMode::SourceOver,
        BlendMode::SourceIn,
        BlendMode::SourceOut,
        BlendMode::SourceAtop,
        BlendMode::DestinationOver,
        BlendMode::DestinationIn,
        BlendMode::DestinationOut,
        BlendMode::DestinationAtop,
        BlendMode::Plus,
        BlendMode::Source,
        BlendMode::Xor,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::Darken,
        BlendMode::Lighten,
        BlendMode::ColorDodge,
        BlendMode::ColorBurn,
        BlendMode::HardLight,
        BlendMode::SoftLight,
        BlendMode::Difference,
        BlendMode::Exclusion,
        BlendMode::Hue,
        BlendMode::Saturation,
        BlendMode::Color,
        BlendMode::Luminosity,
    ];
    if index == 100.0 {
        return BlendMode::Clear;
    }
    MODES
        .get(index as usize)
        .copied()
        .unwrap_or(BlendMode::SourceOver)
}

/// The drawing options the prelude sends with a path, in this order: global alpha, blend, even-odd,
/// line width, cap, join, miter limit, dash offset, the transform's six numbers, then the dashes.
struct Opts<'a>(&'a [f64]);

impl Opts<'_> {
    fn at(&self, i: usize, default: f64) -> f64 {
        self.0
            .get(i)
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(default)
    }
    fn alpha(&self) -> f32 {
        self.at(0, 1.0).clamp(0.0, 1.0) as f32
    }
    fn blend(&self) -> BlendMode {
        blend(self.at(1, 0.0))
    }
    fn rule(&self) -> FillRule {
        if self.at(2, 0.0) != 0.0 {
            FillRule::EvenOdd
        } else {
            FillRule::Winding
        }
    }
    fn transform(&self) -> Transform {
        let m: Vec<f32> = (8..14)
            .map(|i| self.at(i, if i == 8 || i == 11 { 1.0 } else { 0.0 }) as f32)
            .collect();
        Transform::from_row(m[0], m[1], m[2], m[3], m[4], m[5])
    }
    fn stroke(&self) -> Stroke {
        let dashes: Vec<f32> = self.0.iter().skip(14).map(|&d| d as f32).collect();
        Stroke {
            width: self.at(3, 1.0).max(0.0) as f32,
            miter_limit: self.at(6, 10.0).max(1.0) as f32,
            line_cap: match self.at(4, 0.0) as u32 {
                1 => LineCap::Round,
                2 => LineCap::Square,
                _ => LineCap::Butt,
            },
            line_join: match self.at(5, 0.0) as u32 {
                1 => LineJoin::Round,
                2 => LineJoin::Bevel,
                _ => LineJoin::Miter,
            },
            dash: if dashes.is_empty() {
                None
            } else {
                StrokeDash::new(dashes, self.at(7, 0.0) as f32)
            },
        }
    }
}

/// A path from the prelude's list: 0 move x y, 1 line x y, 2 quad x1 y1 x y, 3 cubic x1 y1 x2 y2 x y,
/// 4 close. `None` for an empty or malformed list.
fn path(list: &[f64]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let mut i = 0;
    let f = |i: usize| {
        list.get(i)
            .copied()
            .filter(|v| v.is_finite())
            .map(|v| v as f32)
    };
    while i < list.len() {
        match list[i] as u32 {
            0 => {
                pb.move_to(f(i + 1)?, f(i + 2)?);
                i += 3;
            }
            1 => {
                pb.line_to(f(i + 1)?, f(i + 2)?);
                i += 3;
            }
            2 => {
                pb.quad_to(f(i + 1)?, f(i + 2)?, f(i + 3)?, f(i + 4)?);
                i += 5;
            }
            3 => {
                pb.cubic_to(
                    f(i + 1)?,
                    f(i + 2)?,
                    f(i + 3)?,
                    f(i + 4)?,
                    f(i + 5)?,
                    f(i + 6)?,
                );
                i += 7;
            }
            4 => {
                pb.close();
                i += 1;
            }
            _ => return None,
        }
    }
    pb.finish()
}

/// A colour from 0–255 channels and a 0–1 alpha, with the global alpha folded in.
fn color(r: f64, g: f64, b: f64, a: f64, alpha: f32) -> Color {
    let c = |v: f64| (v.clamp(0.0, 255.0) / 255.0) as f32;
    Color::from_rgba(c(r), c(g), c(b), (a.clamp(0.0, 1.0) as f32) * alpha).unwrap_or(Color::BLACK)
}

/// The paint for a style list: [0, r, g, b, a], [1, x0, y0, x1, y1, n, stops],
/// [2, x0, y0, r0, x1, y1, r1, n, stops] or [4, startAngle, x, y, n, stops] (each stop being offset,
/// r, g, b, a), or a pattern [3, source kind, source, repetition, a, b, c, d, e, f] whose bitmap the
/// caller found (`pattern`, already padded for `no-repeat`). A gradient's points and a pattern's
/// tiles are in the page's coordinates, so their shader takes the transform.
fn paint<'a>(
    style: &[f64],
    alpha: f32,
    mode: BlendMode,
    transform: Transform,
    pattern: Option<&'a Pixmap>,
) -> Option<Paint<'a>> {
    let v = |i: usize| style.get(i).copied().filter(|x| x.is_finite());
    let stops = |from: usize| -> Option<Vec<GradientStop>> {
        let n = v(from)? as usize;
        (0..n.min(256))
            .map(|k| {
                let at = from + 1 + k * 5;
                Some(GradientStop::new(
                    v(at)? as f32,
                    color(v(at + 1)?, v(at + 2)?, v(at + 3)?, v(at + 4)?, alpha),
                ))
            })
            .collect()
    };
    let shader = match v(0)? as u32 {
        0 => Shader::SolidColor(color(v(1)?, v(2)?, v(3)?, v(4)?, alpha)),
        1 => LinearGradient::new(
            Point::from_xy(v(1)? as f32, v(2)? as f32),
            Point::from_xy(v(3)? as f32, v(4)? as f32),
            stops(5)?,
            SpreadMode::Pad,
            transform,
        )?,
        2 => RadialGradient::new(
            Point::from_xy(v(1)? as f32, v(2)? as f32),
            v(3)? as f32,
            Point::from_xy(v(4)? as f32, v(5)? as f32),
            v(6)? as f32,
            stops(7)?,
            SpreadMode::Pad,
            transform,
        )?,
        3 => {
            let source = pattern?;
            let m: Vec<f32> = (4..10)
                .map(|i| v(i).unwrap_or(if i == 4 || i == 7 { 1.0 } else { 0.0 }) as f32)
                .collect();
            let mut local = Transform::from_row(m[0], m[1], m[2], m[3], m[4], m[5]);
            // `no-repeat`'s bitmap has a transparent border of one pixel, which `Pad` spreads.
            let spread = if v(3)? as u32 == 3 {
                local = local.pre_translate(-1.0, -1.0);
                SpreadMode::Pad
            } else {
                SpreadMode::Repeat
            };
            Pattern::new(
                source.as_ref(),
                spread,
                FilterQuality::Bilinear,
                alpha,
                transform.pre_concat(local),
            )
        }
        4 => {
            // The shader's x axis is the start ray and its sweep turns that way with y down, so a
            // plain rotation puts the start ray at the angle the page asked for: zero is three
            // o'clock, and positive angles turn clockwise on screen.
            let (sin, cos) = v(1)?.sin_cos();
            let (sin, cos) = (sin as f32, cos as f32);
            let local = Transform::from_row(cos, sin, -sin, cos, v(2)? as f32, v(3)? as f32);
            if !local.is_finite() {
                return None;
            }
            SweepGradient::new(
                Point::from_xy(0.0, 0.0),
                0.0,
                360.0,
                stops(4)?,
                SpreadMode::Pad,
                transform.pre_concat(local),
            )?
        }
        _ => return None,
    };
    Some(Paint {
        shader,
        blend_mode: mode,
        anti_alias: true,
        ..Paint::default()
    })
}

impl Canvases {
    /// Gives the canvas at node `id` a fresh, transparent bitmap of `width` × `height` (a canvas's
    /// `width`/`height` change, or its first context). Answers whether it has a bitmap: past the caps
    /// it has none and draws nothing.
    pub(crate) fn init(&mut self, id: usize, width: u32, height: u32) -> bool {
        if let Some(old) = self.map.remove(&id) {
            self.bytes -= old.pixmap.as_ref().map_or(0, |p| p.data().len() as u64);
            self.saved_bytes -= old
                .saved
                .iter()
                .map(|c| clip_bytes(c.as_ref()))
                .sum::<u64>();
        }
        let pixels = u64::from(width) * u64::from(height);
        let fits = pixels > 0
            && pixels <= MAX_CANVAS_PIXELS
            && self.bytes + pixels * 4 <= MAX_CANVAS_BYTES
            && self.map.len() < MAX_CANVASES;
        let pixmap = if fits {
            Pixmap::new(width, height)
        } else {
            None
        };
        self.bytes += pixmap.as_ref().map_or(0, |p| p.data().len() as u64);
        let ok = pixmap.is_some();
        self.map.insert(
            id,
            Canvas {
                width,
                height,
                pixmap,
                clip: None,
                saved: Vec::new(),
                dirty: true,
                shadow: None,
            },
        );
        ok
    }

    /// Fills (`kind` 0), strokes (1) or clips to (2) a path given in device coordinates.
    pub(crate) fn path(
        &mut self,
        id: usize,
        kind: u32,
        list: &[f64],
        style: &[f64],
        opts: &[f64],
        pattern: Option<&Pixmap>,
    ) {
        let Some(c) = self.map.get_mut(&id) else {
            return;
        };
        let (Some(pixmap), Some(device)) = (c.pixmap.as_mut(), path(list)) else {
            return;
        };
        let opts = Opts(opts);
        let transform = opts.transform();
        match kind {
            0 => {
                if let Some(paint) = paint(style, opts.alpha(), opts.blend(), transform, pattern) {
                    // `clearRect` casts no shadow.
                    if let Some(shadow) = c.shadow.filter(|_| opts.blend() != BlendMode::Clear) {
                        cast(pixmap, c.clip.as_ref(), shadow, |layer| {
                            layer.fill_path(
                                &device,
                                &paint,
                                opts.rule(),
                                Transform::identity(),
                                None,
                            );
                        });
                    }
                    pixmap.fill_path(
                        &device,
                        &paint,
                        opts.rule(),
                        Transform::identity(),
                        c.clip.as_ref(),
                    );
                    c.dirty = true;
                }
            }
            1 => {
                // The points were placed with the transform of their time; the stroke is drawn with
                // this one, so its width and dashes scale with it.
                let local = transform
                    .invert()
                    .and_then(|inv| device.clone().transform(inv));
                let (shape, xf) = match local {
                    Some(local) => (local, transform),
                    None => (device, Transform::identity()),
                };
                // The paint's shader already maps through `xf`, so it is given in local coordinates.
                if let Some(paint) = paint(
                    style,
                    opts.alpha(),
                    opts.blend(),
                    Transform::identity(),
                    pattern,
                ) {
                    if let Some(shadow) = c.shadow {
                        cast(pixmap, c.clip.as_ref(), shadow, |layer| {
                            layer.stroke_path(&shape, &paint, &opts.stroke(), xf, None);
                        });
                    }
                    pixmap.stroke_path(&shape, &paint, &opts.stroke(), xf, c.clip.as_ref());
                    c.dirty = true;
                }
            }
            _ => {
                let rule = opts.rule();
                match c.clip.as_mut() {
                    Some(mask) => mask.intersect_path(&device, rule, true, Transform::identity()),
                    None => {
                        if let Some(mut mask) = Mask::new(c.width, c.height) {
                            mask.fill_path(&device, rule, true, Transform::identity());
                            c.clip = Some(mask);
                        }
                    }
                }
            }
        }
    }

    /// Sets the shadow the canvas's drawing casts: [r, g, b, a, blur, offset x, offset y], colour channels
    /// 0–255 and alpha 0–1; none when it is transparent or has neither blur nor offset, as the spec says.
    pub(crate) fn set_shadow(&mut self, id: usize, list: &[f64]) {
        let Some(c) = self.map.get_mut(&id) else {
            return;
        };
        let v = |i: usize| {
            list.get(i)
                .copied()
                .filter(|x| x.is_finite())
                .unwrap_or(0.0) as f32
        };
        let shadow = Shadow {
            color: [
                v(0) / 255.0,
                v(1) / 255.0,
                v(2) / 255.0,
                v(3).clamp(0.0, 1.0),
            ],
            blur: v(4).max(0.0),
            dx: v(5),
            dy: v(6),
        };
        let visible =
            shadow.color[3] > 0.0 && (shadow.blur > 0.0 || shadow.dx != 0.0 || shadow.dy != 0.0);
        c.shadow = visible.then_some(shadow);
    }

    /// `save()` (0) keeps the clip, `restore()` (1) puts the kept one back, 2 drops every clip.
    pub(crate) fn state(&mut self, id: usize, op: u32) {
        let Some(c) = self.map.get_mut(&id) else {
            return;
        };
        match op {
            0 if c.saved.len() < 1024 => {
                // Past the cap the state is saved without its clip, so the matching `restore()`
                // draws unclipped: wrong pixels for a page that saves that much, never more memory.
                let clip = c
                    .clip
                    .as_ref()
                    .filter(|m| self.saved_bytes + clip_bytes(Some(m)) <= MAX_SAVED_CLIP_BYTES)
                    .cloned();
                self.saved_bytes += clip_bytes(clip.as_ref());
                c.saved.push(clip);
            }
            1 => {
                if let Some(clip) = c.saved.pop() {
                    self.saved_bytes -= clip_bytes(clip.as_ref());
                    c.clip = clip;
                }
            }
            2 => {
                c.clip = None;
                self.saved_bytes -= c.saved.iter().map(|c| clip_bytes(c.as_ref())).sum::<u64>();
                c.saved.clear();
            }
            _ => {}
        }
    }

    /// The canvas's pixels in `x, y, w, h` as straight RGBA bytes; outside the bitmap (or with none) is
    /// transparent. The caller has already capped `w * h`.
    pub(crate) fn read(&self, id: usize, x: i64, y: i64, w: u32, h: u32) -> Vec<u8> {
        let mut out = vec![0u8; w as usize * h as usize * 4];
        let Some(pixmap) = self.map.get(&id).and_then(|c| c.pixmap.as_ref()) else {
            return out;
        };
        let pixels = pixmap.pixels();
        let (pw, ph) = (i64::from(pixmap.width()), i64::from(pixmap.height()));
        for row in inside(y, h, ph) {
            let sy = y + row;
            for col in inside(x, w, pw) {
                let sx = x + col;
                let p = pixels[(sy * pw + sx) as usize].demultiply();
                let at = ((row * i64::from(w) + col) * 4) as usize;
                out[at..at + 4].copy_from_slice(&[p.red(), p.green(), p.blue(), p.alpha()]);
            }
        }
        out
    }

    /// `putImageData`: straight RGBA `data` of `w` × `h` replaces the pixels at `x, y`, with no blending
    /// or clip, as the spec says.
    pub(crate) fn write(&mut self, id: usize, x: i64, y: i64, w: u32, h: u32, data: &[u8]) {
        let Some(c) = self.map.get_mut(&id) else {
            return;
        };
        let Some(pixmap) = c.pixmap.as_mut() else {
            return;
        };
        let (pw, ph) = (i64::from(pixmap.width()), i64::from(pixmap.height()));
        let bytes = pixmap.data_mut();
        for row in inside(y, h, ph) {
            let dy = y + row;
            for col in inside(x, w, pw) {
                let dx = x + col;
                let at = ((row * i64::from(w) + col) * 4) as usize;
                let Some(src) = data.get(at..at + 4) else {
                    return;
                };
                let a = u32::from(src[3]);
                let pm = |v: u8| ((u32::from(v) * a + 127) / 255) as u8;
                let to = ((dy * pw + dx) * 4) as usize;
                bytes[to..to + 4].copy_from_slice(&[pm(src[0]), pm(src[1]), pm(src[2]), src[3]]);
            }
        }
        c.dirty = true;
    }

    /// A copy of another canvas's bitmap, for `drawImage` (a copy, so a canvas may draw itself).
    pub(crate) fn snapshot(&self, id: usize) -> Option<Pixmap> {
        self.map.get(&id)?.pixmap.clone()
    }

    /// `drawImage`: the `sx, sy, sw, sh` part of `source` into the `dx, dy, dw, dh` rectangle, in the
    /// page's coordinates under the transform in `opts` (alpha, blend, the transform's six numbers, and
    /// whether to smooth).
    pub(crate) fn image(&mut self, id: usize, source: &Pixmap, rect: &[f64], opts: &[f64]) {
        let Some(c) = self.map.get_mut(&id) else {
            return;
        };
        let Some(pixmap) = c.pixmap.as_mut() else {
            return;
        };
        let r = |i: usize| {
            rect.get(i)
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or(-1.0) as f32
        };
        let o =
            |i: usize, d: f64| opts.get(i).copied().filter(|v| v.is_finite()).unwrap_or(d) as f32;
        let (sw0, sh0) = (source.width() as f32, source.height() as f32);
        let (sx, sy) = (r(0).max(0.0), r(1).max(0.0));
        let sw = if r(2) < 0.0 { sw0 } else { r(2) };
        let sh = if r(3) < 0.0 { sh0 } else { r(3) };
        let (dx, dy) = (r(4), r(5));
        let dw = if r(6) < 0.0 { sw } else { r(6) };
        let dh = if r(7) < 0.0 { sh } else { r(7) };
        if sw <= 0.0 || sh <= 0.0 || dw == 0.0 || dh == 0.0 {
            return;
        }
        let Some(dest) = Rect::from_xywh(dx.min(dx + dw), dy.min(dy + dh), dw.abs(), dh.abs())
        else {
            return;
        };
        let (kx, ky) = (dw / sw, dh / sh);
        let local = Transform::from_row(kx, 0.0, 0.0, ky, dx - sx * kx, dy - sy * ky);
        let quality = if o(9, 1.0) != 0.0 {
            FilterQuality::Bilinear
        } else {
            FilterQuality::Nearest
        };
        let shader = Pattern::new(
            source.as_ref(),
            SpreadMode::Pad,
            quality,
            o(0, 1.0).clamp(0.0, 1.0),
            local,
        );
        let paint = Paint {
            shader,
            blend_mode: blend(f64::from(o(1, 0.0))),
            anti_alias: true,
            ..Paint::default()
        };
        let transform = Transform::from_row(
            o(2, 1.0),
            o(3, 0.0),
            o(4, 0.0),
            o(5, 1.0),
            o(6, 0.0),
            o(7, 0.0),
        );
        if let Some(shadow) = c.shadow {
            cast(pixmap, c.clip.as_ref(), shadow, |layer| {
                layer.fill_rect(dest, &paint, transform, None);
            });
        }
        pixmap.fill_rect(dest, &paint, transform, c.clip.as_ref());
        c.dirty = true;
    }

    /// `fillText` (`stroke` false) or `strokeText`: glyph outlines laid out with their baseline start at
    /// 0, 0, placed at `x, y` (already moved for alignment and baseline) and squeezed by `squeeze`
    /// across, under the transform in `opts`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text(
        &mut self,
        id: usize,
        stroke: bool,
        glyphs: &Path,
        x: f32,
        y: f32,
        squeeze: f32,
        style: &[f64],
        opts: &[f64],
        pattern: Option<&Pixmap>,
    ) {
        let Some(c) = self.map.get_mut(&id) else {
            return;
        };
        let Some(pixmap) = c.pixmap.as_mut() else {
            return;
        };
        let opts = Opts(opts);
        let place = Transform::from_row(squeeze, 0.0, 0.0, 1.0, x, y);
        // The style's gradient is in the page's coordinates, not the text's own.
        let Some(back) = place.invert() else { return };
        let Some(paint) = paint(style, opts.alpha(), opts.blend(), back, pattern) else {
            return;
        };
        let transform = opts.transform().pre_concat(place);
        if let Some(shadow) = c.shadow {
            cast(pixmap, c.clip.as_ref(), shadow, |layer| {
                if stroke {
                    layer.stroke_path(glyphs, &paint, &opts.stroke(), transform, None);
                } else {
                    layer.fill_path(glyphs, &paint, FillRule::Winding, transform, None);
                }
            });
        }
        if stroke {
            pixmap.stroke_path(glyphs, &paint, &opts.stroke(), transform, c.clip.as_ref());
        } else {
            pixmap.fill_path(
                glyphs,
                &paint,
                FillRule::Winding,
                transform,
                c.clip.as_ref(),
            );
        }
        c.dirty = true;
    }

    /// Bytes the saved clips hold now, counted from the masks themselves: a test seam for
    /// [`MAX_SAVED_CLIP_BYTES`].
    pub(crate) fn saved_clip_bytes(&self) -> u64 {
        self.map
            .values()
            .flat_map(|c| &c.saved)
            .map(|clip| clip_bytes(clip.as_ref()))
            .sum()
    }

    /// The canvas as a PNG file (an empty bitmap for a canvas with none).
    pub(crate) fn png(&self, id: usize) -> Vec<u8> {
        let (w, h) = self.map.get(&id).map_or((0, 0), |c| (c.width, c.height));
        let (w, h) = if u64::from(w) * u64::from(h) > MAX_CANVAS_PIXELS {
            (0, 0)
        } else {
            (w, h)
        };
        let pixels = self.read(id, 0, 0, w, h);
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, w.max(1), h.max(1));
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let data = if w == 0 || h == 0 {
                vec![0u8; 4]
            } else {
                pixels
            };
            if let Ok(mut writer) = encoder.write_header() {
                writer.write_image_data(&data).ok();
            }
        }
        out
    }

    /// The canvases changed since the last call, each as (node id, width, height, straight RGBA), for
    /// the engine to put on the elements.
    pub(crate) fn take_dirty(&mut self) -> Vec<(usize, u32, u32, Arc<Vec<u8>>)> {
        let ids: Vec<usize> = self
            .map
            .iter()
            .filter(|(_, c)| c.dirty && c.pixmap.is_some())
            .map(|(&id, _)| id)
            .collect();
        ids.into_iter()
            .map(|id| {
                let c = self.map.get_mut(&id).expect("listed");
                c.dirty = false;
                let (w, h) = (c.width, c.height);
                (id, w, h, Arc::new(self.read(id, 0, 0, w, h)))
            })
            .collect()
    }
}

/// An `<img>`'s decoded pixels (straight RGBA) as a premultiplied bitmap, for `drawImage`.
pub(crate) fn pixmap_from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Pixmap> {
    if u64::from(width) * u64::from(height) > MAX_CANVAS_PIXELS {
        return None;
    }
    let mut pixmap = Pixmap::new(width, height)?;
    let bytes = pixmap.data_mut();
    for (to, from) in bytes
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(rgba.as_chunks::<4>().0)
    {
        let a = u32::from(from[3]);
        let pm = |v: u8| ((u32::from(v) * a + 127) / 255) as u8;
        to.copy_from_slice(&[pm(from[0]), pm(from[1]), pm(from[2]), from[3]]);
    }
    Some(pixmap)
}

/// A pattern's bitmap for its repetition: `no-repeat` (3) gets a transparent border of one pixel, so
/// spreading its edge spreads nothing.
pub(crate) fn pattern_bitmap(source: Pixmap, repetition: u32) -> Option<Pixmap> {
    if repetition != 3 {
        return Some(source);
    }
    let mut padded = Pixmap::new(source.width() + 2, source.height() + 2)?;
    padded.draw_pixmap(
        1,
        1,
        source.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    Some(padded)
}

/// `isPointInPath` (`kind` 0, with the fill rule in `opts`) and `isPointInStroke` (1, with the line
/// settings in `opts`): whether the pixel centre at `x, y`, in device coordinates, is inside the path
/// given in device coordinates, or inside its stroke drawn under the transform in `opts`.
pub(crate) fn hit(kind: u32, list: &[f64], x: f64, y: f64, opts: &[f64]) -> bool {
    let (Some(device), true) = (path(list), x.is_finite() && y.is_finite()) else {
        return false;
    };
    let opts = Opts(opts);
    let (shape, rule) = if kind == 1 {
        let transform = opts.transform();
        let Some(local) = transform.invert().and_then(|inv| device.transform(inv)) else {
            return false;
        };
        let Some(stroked) = local
            .stroke(&opts.stroke(), 1.0)
            .and_then(|p| p.transform(transform))
        else {
            return false;
        };
        (stroked, FillRule::Winding)
    } else {
        (device, opts.rule())
    };
    let Some(mut mask) = Mask::new(1, 1) else {
        return false;
    };
    let at = Transform::from_translate(0.5 - x as f32, 0.5 - y as f32);
    mask.fill_path(&shape, rule, false, at);
    mask.data()[0] > 0
}

/// The offsets into a run of `len` pixels placed at `at` that land inside `0..size`: the work of a
/// read or write is the part on the bitmap, whatever size and place the page claims, and `at + i`
/// cannot overflow for an offset `i` in the range.
fn inside(at: i64, len: u32, size: i64) -> std::ops::Range<i64> {
    let len = i64::from(len);
    let start = at.saturating_neg().clamp(0, len);
    let end = size.saturating_sub(at).clamp(start, len);
    start..end
}
