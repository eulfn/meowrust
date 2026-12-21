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
use winit::keyboard::KeyCode;

use crate::nav::{UrlEntry, flat};
use crate::store::{Store, Suggestion};

/// The bar's height in CSS pixels; the window's scale factor turns it into device pixels.
pub const BAR_HEIGHT: f64 = 3.0;

/// The bar's colour: a plain blue that reads over light and dark pages alike.
const BAR_COLOR: Color = Color::from_rgb8(0x3b, 0x82, 0xf6);

/// The tab strip's height in CSS pixels.
pub const STRIP_HEIGHT: f64 = 22.0;

/// The widest a tab's slot gets, in CSS pixels; a window with few tabs does not stretch them.
pub const MAX_TAB_WIDTH: f64 = 220.0;

/// A tab's close button: a square this many CSS pixels wide at the right end of its slot, centred top to
/// bottom, with [`TAB_PAD`]'s half as its margin from the slot's edge.
pub const CLOSE_SIZE: f64 = 14.0;

/// The new-tab button's width in CSS pixels; it follows the last tab and is as tall as the strip.
pub const NEW_TAB_WIDTH: f64 = 22.0;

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

/// The address row's height in CSS pixels (The address bar is a drawn field): always shown, under the
/// tab strip when there is one.
pub const ADDRESS_HEIGHT: f64 = 26.0;

/// The address text's size in CSS pixels, and the field's margin inside the row and the text's inside
/// the field.
const ADDRESS_FONT: f32 = 13.0;
const ADDRESS_PAD: f64 = 4.0;

/// An address is cut to this many characters before it is shaped: a page can make its URL as long as
/// it likes, and the field shows only its start.
const ADDRESS_CHARS: usize = 2048;

/// The row behind the field, and the field itself.
const ADDRESS_ROW_COLOR: Color = Color::from_rgb8(0xe8, 0xea, 0xee);
const FIELD_COLOR: Color = Color::from_rgb8(0xff, 0xff, 0xff);

/// What the address field shows: the address (or what is being typed), and the caret's byte offset in
/// it while the field has the focus.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddressField {
    pub text: String,
    pub caret: Option<usize>,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct AddressDropdown {
    typed: Option<String>,
    rows: Vec<Suggestion>,
    highlighted: Option<usize>,
}

impl AddressDropdown {
    pub fn update(&mut self, typed: Option<&str>, store: &Store) {
        if self.typed.as_deref() != typed {
            self.typed = typed.map(str::to_owned);
            self.rows = typed.map_or_else(Vec::new, |text| store.suggestions(text, 6));
            self.highlighted = None;
        }
    }

    pub fn dismiss(&mut self) -> bool {
        let visible = !self.rows.is_empty();
        self.rows.clear();
        self.highlighted = None;
        visible
    }

    /// True when the dropdown owns the key. A second Escape falls through to the field.
    pub fn key(&mut self, code: KeyCode, plain: bool) -> bool {
        match code {
            KeyCode::Escape => self.dismiss(),
            KeyCode::ArrowUp | KeyCode::ArrowDown if plain => {
                self.step(code == KeyCode::ArrowUp);
                true
            }
            _ => false,
        }
    }

    fn step(&mut self, up: bool) {
        if up {
            self.highlighted = self.highlighted.and_then(|row| row.checked_sub(1));
        } else if !self.rows.is_empty() {
            let row = self.highlighted.map_or(0, |row| row + 1);
            self.highlighted = Some(row.min(self.rows.len() - 1));
        }
    }

    pub fn input<'a>(&'a self, typed: &'a str) -> &'a str {
        self.highlighted
            .map_or(typed, |row| self.rows[row].entry.url.as_str())
    }

    fn row(strip: &TabStrip, scale: f64, width: u32, index: usize) -> Rect {
        let address = address_row(strip, scale, width);
        let top = address.y1 + index as f64 * address.height();
        Rect::new(
            address.x0,
            top,
            address.x1,
            address.y1 + (index + 1) as f64 * address.height(),
        )
    }

    pub fn hit(&self, strip: &TabStrip, scale: f64, width: u32, x: f64, y: f64) -> Option<&str> {
        self.rows
            .iter()
            .enumerate()
            .find_map(|(index, suggestion)| {
                let row = Self::row(strip, scale, width, index);
                (x >= row.x0 && x < row.x1 && y >= row.y0 && y < row.y1)
                    .then_some(suggestion.entry.url.as_str())
            })
    }

    fn paint<P: PaintScene>(&self, scene: &mut P, strip: &TabStrip, scale: f64, width: u32) {
        let pad = ADDRESS_PAD * usable(scale);
        for (index, suggestion) in self.rows.iter().enumerate() {
            let row = Self::row(strip, scale, width, index);
            let background = if self.highlighted == Some(index) {
                SELECTION_COLOR
            } else {
                ADDRESS_ROW_COLOR
            };
            fill(scene, background, row);
            let entry = &suggestion.entry;
            let split = if entry.title.is_empty() {
                row.x0
            } else {
                row.x1 * 0.4
            };
            for (text, left, right) in [(&entry.title, row.x0, split), (&entry.url, split, row.x1)]
            {
                if right - left <= 2.0 * pad {
                    continue;
                }
                let clip = Rect::new(left + pad, row.y0, right - pad, row.y1);
                scene.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &clip);
                with_address_layout(&flat(text, ADDRESS_CHARS), scale, |layout| {
                    let top = row.y0 + (row.height() - f64::from(layout.height())) / 2.0;
                    paint_layout(scene, layout, Affine::translate((clip.x0, top)));
                });
                scene.pop_layer();
            }
        }
    }
}

const SELECTION_COLOR: Color = Color::from_rgb8(0xbf, 0xdb, 0xfe);

#[derive(Default)]
pub struct AddressSelection {
    anchor: Option<usize>,
    last_press: Option<(usize, Instant)>,
}

impl AddressSelection {
    pub fn press(&mut self, entry: &mut UrlEntry, caret: usize, now: Instant) {
        if self.last_press.take().is_some_and(|(at, then)| {
            at == caret && now.duration_since(then) <= Duration::from_millis(500)
        }) {
            entry.select_word_at(caret);
            self.anchor = None;
        } else {
            entry.place_caret(caret);
            self.anchor = Some(entry.at());
            self.last_press = Some((caret, now));
        }
    }

    pub fn drag(&mut self, entry: &mut UrlEntry, caret: usize) -> bool {
        let Some(anchor) = self.anchor else {
            return false;
        };
        if caret != anchor {
            self.last_press = None;
        }
        entry.select_range(anchor, caret);
        true
    }

    pub fn is_dragging(&self) -> bool {
        self.anchor.is_some()
    }

    pub fn release(&mut self) {
        self.anchor = None;
    }
}

/// The address row in device pixels: the window's width, right under the tab strip (at the top with one
/// tab).
pub fn address_row(strip: &TabStrip, scale: f64, width: u32) -> Rect {
    let top = strip_height(strip, scale);
    Rect::new(
        0.0,
        top,
        f64::from(width),
        top + ADDRESS_HEIGHT * usable(scale),
    )
}

/// How far down the page starts, in whole device pixels: the strip and the address row, rounded up so no
/// row of the page slides under them. The shell gives this to the page as its top inset.
pub fn chrome_inset(strip: &TabStrip, scale: f64) -> u32 {
    address_row(strip, scale, 0).y1.ceil() as u32
}

/// The white field inside the address row.
fn field_box(row: Rect, scale: f64) -> Rect {
    row.inset(-ADDRESS_PAD * usable(scale))
}

/// The stop button's side in CSS pixels (The loading bar has a stop button).
pub const STOP_SIZE: f64 = 18.0;

/// The stop button in device pixels while a page loads: a square at the right end of the address
/// row, inside its margin. `None` with nothing loading, so the row is all field then.
pub fn stop_button(strip: &TabStrip, scale: f64, width: u32, loading: bool) -> Option<Rect> {
    if !loading {
        return None;
    }
    let scale = usable(scale);
    let row = address_row(strip, scale, width);
    let side = STOP_SIZE * scale;
    let x1 = row.x1 - ADDRESS_PAD * scale;
    let y0 = row.y0 + (row.height() - side) / 2.0;
    let button = Rect::new(x1 - side, y0, x1, y0 + side);
    (button.x0 > row.x0).then_some(button)
}

/// What a left press in the address row means (The loading bar has a stop button).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowPress {
    /// The stop button while loading: stop the load, as Esc does.
    Stop,
    /// The field: focus it, with the caret where it was pressed.
    Field,
    /// Not in the address row at all: the strip's or the page's.
    Outside,
}

/// The one decision a left press at (`x`, `y`) device pixels goes through in the address row.
pub fn row_press(
    strip: &TabStrip,
    scale: f64,
    width: u32,
    loading: bool,
    x: f64,
    y: f64,
) -> RowPress {
    let point = kurbo::Point::new(x, y);
    if !address_row(strip, scale, width).contains(point) {
        return RowPress::Outside;
    }
    if stop_button(strip, scale, width, loading).is_some_and(|stop| stop.contains(point)) {
        RowPress::Stop
    } else {
        RowPress::Field
    }
}

/// The address as it is drawn: its first [`ADDRESS_CHARS`] characters.
fn drawn_address(text: &str) -> &str {
    match text.char_indices().nth(ADDRESS_CHARS) {
        Some((end, _)) => &text[..end],
        None => text,
    }
}

/// Lay `text` out on one line in the address font and hand the layout to `use_it`.
fn with_address_layout<R>(
    text: &str,
    scale: f64,
    use_it: impl FnOnce(&parley::Layout<[u8; 4]>) -> R,
) -> R {
    TEXT.with(|cell| {
        let mut cell = cell.borrow_mut();
        let (fonts, layouts) =
            cell.get_or_insert_with(|| (crate::page_font_ctx(), LayoutContext::new()));
        let mut builder = layouts.ranged_builder(fonts, text, usable(scale) as f32, true);
        builder.push_default(FontFamily::from(GenericFamily::SansSerif));
        builder.push_default(parley::StyleProperty::FontSize(ADDRESS_FONT));
        let mut layout = builder.build(text);
        layout.break_all_lines(None);
        use_it(&layout)
    })
}

/// Where the address text starts, in device pixels.
fn address_left(strip: &TabStrip, scale: f64, width: u32) -> f64 {
    field_box(address_row(strip, scale, width), scale).x0 + ADDRESS_PAD * usable(scale)
}

/// The caret's byte offset for a click at `x` device pixels in the address field showing `text`: before
/// the character whose left half is under the click, the start left of the text and the end past it.
pub fn address_caret_at(strip: &TabStrip, scale: f64, width: u32, text: &str, x: f64) -> usize {
    let drawn = drawn_address(text);
    let left = address_left(strip, scale, width);
    with_address_layout(drawn, scale, |layout| {
        parley::Cursor::from_point(layout, (x - left) as f32, 0.0).index()
    })
    .min(drawn.len())
}

/// The x of the caret at byte offset `index` of `text`, in device pixels: the left edge of the
/// character there.
pub fn address_caret_x(strip: &TabStrip, scale: f64, width: u32, text: &str, index: usize) -> f64 {
    let drawn = drawn_address(text);
    let left = address_left(strip, scale, width);
    let index = drawn.floor_char_boundary(index.min(drawn.len()));
    with_address_layout(drawn, scale, |layout| {
        let cursor = parley::Cursor::from_byte_index(layout, index, parley::Affinity::Downstream);
        left + cursor.geometry(layout, 1.0).x0
    })
}

/// Draw the address row and its field: the text, and the caret while the field has the focus.
fn paint_address<P: PaintScene>(
    scene: &mut P,
    strip: &TabStrip,
    field: &AddressField,
    scale: f64,
    width: u32,
    loading: bool,
    selection: Option<(usize, usize)>,
) {
    let row = address_row(strip, scale, width);
    fill(scene, ADDRESS_ROW_COLOR, row);
    let stop = stop_button(strip, scale, width, loading);
    let mut inner = field_box(row, scale);
    if let Some(stop) = stop {
        // The field ends before the stop button, so the address never runs under it.
        inner.x1 = (stop.x0 - ADDRESS_PAD * usable(scale)).max(inner.x0);
    }
    fill(scene, FIELD_COLOR, inner);
    let drawn = drawn_address(&field.text);
    let left = address_left(strip, scale, width);
    scene.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &inner);
    if let Some((from, to)) = selection {
        let x = |index| address_caret_x(strip, scale, width, &field.text, index);
        let (start, end) = (x(from), x(to));
        fill(
            scene,
            SELECTION_COLOR,
            Rect::new(start.min(end), inner.y0, start.max(end), inner.y1),
        );
    }
    with_address_layout(drawn, scale, |layout| {
        let top = inner.y0 + ((inner.height() - f64::from(layout.height())) / 2.0).max(0.0);
        paint_layout(scene, layout, Affine::translate((left, top)));
    });
    scene.pop_layer();
    if let Some(caret) = field.caret {
        let x = address_caret_x(strip, scale, width, &field.text, caret).min(inner.x1);
        let pad = 2.0 * usable(scale);
        scene.stroke(
            &kurbo::Stroke::new(usable(scale)),
            Affine::IDENTITY,
            TITLE_COLOR,
            None,
            &kurbo::Line::new((x, inner.y0 + pad), (x, inner.y1 - pad)),
            AntiAliasing::Enabled,
        );
    }
    if let Some(stop) = stop {
        paint_cross(scene, stop, scale, true);
    }
}

/// Draw everything the shell owns over the page: the address row, then the tab strip and the loading
/// bar ([`paint_frame`]). This is what the window renderer paints each frame.
pub fn paint_window_chrome<P: PaintScene>(
    scene: &mut P,
    state: &ChromeState,
    strip: &TabStrip,
    field: &AddressField,
    width: u32,
    now: Instant,
) {
    paint_address(
        scene,
        strip,
        field,
        state.scale,
        width,
        state.loading_since.is_some(),
        None,
    );
    paint_frame(scene, state, strip, width, now);
}

/// The strip's share of the room above the page, in whole device pixels (The tab strip has its own room
/// and buttons): its height rounded up, and nothing with fewer than two tabs. [`chrome_inset`] adds the
/// address row under it.
pub fn page_inset(strip: &TabStrip, scale: f64) -> u32 {
    strip_height(strip, scale).ceil() as u32
}

/// Each tab's slot in device pixels, left to right, across a surface `width` wide. The tabs share the
/// width evenly, after the new-tab button's room, none wider than [`MAX_TAB_WIDTH`]; there are none with
/// fewer than two tabs.
pub fn tab_slots(strip: &TabStrip, scale: f64, width: u32) -> Vec<Rect> {
    let height = strip_height(strip, scale);
    if height == 0.0 {
        return Vec::new();
    }
    let scale = usable(scale);
    let count = strip.labels.len() as f64;
    let room = (f64::from(width) - NEW_TAB_WIDTH * scale).max(0.0);
    let step = (room / count).min(MAX_TAB_WIDTH * scale);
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

/// A tab's close button inside its `slot`, in device pixels: a [`CLOSE_SIZE`] square at the slot's right
/// end, centred top to bottom, shrunk to the slot when the slot is narrower.
pub fn close_box(slot: Rect, scale: f64) -> Rect {
    let scale = usable(scale);
    let size = (CLOSE_SIZE * scale).min(slot.width()).min(slot.height());
    let margin = ((TAB_PAD / 2.0) * scale).min((slot.width() - size).max(0.0));
    let x1 = slot.x1 - margin;
    let y0 = slot.y0 + (slot.height() - size) / 2.0;
    Rect::new(x1 - size, y0, x1, y0 + size)
}

/// The new-tab button, in device pixels: right after the last slot, as tall as the strip; `None` with
/// fewer than two tabs, when there is no strip.
pub fn new_tab_button(strip: &TabStrip, scale: f64, width: u32) -> Option<Rect> {
    let slots = tab_slots(strip, scale, width);
    let last = slots.last()?;
    let x0 = last.x1 + TAB_GAP * usable(scale);
    let x1 = (x0 + NEW_TAB_WIDTH * usable(scale)).min(f64::from(width));
    Some(Rect::new(x0.min(x1), 0.0, x1, last.y1))
}

/// Which mouse button pressed on the strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StripButton {
    Left,
    Middle,
}

/// What a press on the strip does. The shell acts on it and keeps the press from the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StripAction {
    /// Show this tab.
    Switch(usize),
    /// Close this tab.
    Close(usize),
    /// Open a new tab.
    NewTab,
    /// The strip took the press, and it does nothing.
    Nothing,
}

/// What a press of `button` at (`x`, `y`) device pixels does on the strip, the one call the shell's
/// window events go through: `None` when the strip is not under the point (or not shown), so the press
/// is the page's. A left press switches to a tab, closes it from its close button, or opens one from
/// the new-tab button; a middle press closes the tab under it, as in other browsers.
pub fn strip_action(
    strip: &TabStrip,
    scale: f64,
    width: u32,
    x: f64,
    y: f64,
    button: StripButton,
) -> Option<StripAction> {
    if y < 0.0 || y >= strip_height(strip, scale) {
        return None;
    }
    let point = kurbo::Point::new(x, y);
    let slots = tab_slots(strip, scale, width);
    if let Some(i) = slots.iter().position(|slot| slot.contains(point)) {
        let on_close = close_box(slots[i], scale).contains(point);
        return Some(match (button, on_close) {
            (StripButton::Middle, _) | (StripButton::Left, true) => StripAction::Close(i),
            (StripButton::Left, false) => StripAction::Switch(i),
        });
    }
    let on_plus = new_tab_button(strip, scale, width).is_some_and(|plus| plus.contains(point));
    Some(if on_plus && button == StripButton::Left {
        StripAction::NewTab
    } else {
        StripAction::Nothing
    })
}

/// A left press on a tab body, with a provisional order until the drop.
pub struct TabDrag {
    bounds: Rect,
    start_x: f64,
    step: f64,
    count: usize,
    from: usize,
    target: Option<usize>,
}

impl TabDrag {
    pub fn press(strip: &TabStrip, scale: f64, width: u32, point: kurbo::Point) -> Option<Self> {
        let StripAction::Switch(from) =
            strip_action(strip, scale, width, point.x, point.y, StripButton::Left)?
        else {
            return None;
        };
        let slots = tab_slots(strip, scale, width);
        Some(Self {
            bounds: Rect::new(0.0, 0.0, f64::from(width), slots[from].y1),
            start_x: point.x,
            step: slots[1].x0,
            count: slots.len(),
            from,
            target: Some(from),
        })
    }

    pub fn moved(&mut self, point: kurbo::Point) {
        if !self.bounds.contains(point) {
            self.target = None;
        } else if self.target.is_some() {
            let slots = (point.x - self.start_x) / self.step;
            let offset = (slots.abs() - 0.5).ceil() * slots.signum();
            let to = (self.from as f64 + offset).clamp(0.0, (self.count - 1) as f64);
            self.target = Some(to as usize);
        }
    }

    pub fn cancel(&mut self) {
        self.target = None;
    }

    pub fn preview(&self, mut strip: TabStrip) -> TabStrip {
        if let Some(to) = self.target
            && strip.labels.len() == self.count
        {
            move_tab(&mut strip.labels, &mut strip.active, self.from, to);
        }
        strip
    }

    /// The tab count is the model's at drop time: if it changed since the press (a page opened or
    /// closed a tab during the drag), the press-time indices no longer name the tabs under the
    /// pointer, so the drop does nothing.
    pub fn drop_at(self, point: kurbo::Point, tabs: usize) -> Option<(usize, usize)> {
        if tabs != self.count {
            return None;
        }
        let to = self.target?;
        self.bounds.contains(point).then_some((self.from, to))
    }
}

// Rotate the crossed slots, equivalent to swapping each neighbour once.
pub(crate) fn move_tab<T>(tabs: &mut [T], active: &mut usize, from: usize, to: usize) {
    if from < to {
        tabs[from..=to].rotate_left(1);
        if (from + 1..=to).contains(active) {
            *active -= 1;
        } else if *active == from {
            *active = to;
        }
    } else if to < from {
        tabs[to..=from].rotate_right(1);
        if (to..from).contains(active) {
            *active += 1;
        } else if *active == from {
            *active = to;
        }
    }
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
        // The title stops where the close button starts, so the two never overlap.
        let close = close_box(*slot, scale);
        let title = Rect::new(slot.x0, slot.y0, close.x0.max(slot.x0), slot.y1);
        scene.push_clip_layer(Fill::NonZero, Affine::IDENTITY, &title);
        paint_title(scene, label, *slot, scale);
        scene.pop_layer();
        paint_cross(scene, close, scale, true);
    }
    if let Some(plus) = new_tab_button(strip, scale, width) {
        fill(scene, TAB_COLOR, plus);
        let side = (CLOSE_SIZE * usable(scale))
            .min(plus.width())
            .min(plus.height());
        let mark = Rect::from_center_size(plus.center(), (side, side));
        paint_cross(scene, mark, scale, false);
    }
}

/// Two strokes inside `area`: an × for a close button (`diagonal`), a + for the new-tab button. A
/// quarter of the box is left clear on each side, so the mark reads at the strip's small size.
fn paint_cross<P: PaintScene>(scene: &mut P, area: Rect, scale: f64, diagonal: bool) {
    let inset = area.width().min(area.height()) / 4.0;
    let inner = area.inset(-inset);
    if inner.width() <= 0.0 || inner.height() <= 0.0 {
        return;
    }
    let lines = if diagonal {
        [
            kurbo::Line::new((inner.x0, inner.y0), (inner.x1, inner.y1)),
            kurbo::Line::new((inner.x0, inner.y1), (inner.x1, inner.y0)),
        ]
    } else {
        let c = inner.center();
        [
            kurbo::Line::new((inner.x0, c.y), (inner.x1, c.y)),
            kurbo::Line::new((c.x, inner.y0), (c.x, inner.y1)),
        ]
    };
    let style = kurbo::Stroke::new(1.25 * usable(scale));
    for line in &lines {
        scene.stroke(
            &style,
            Affine::IDENTITY,
            TITLE_COLOR,
            None,
            line,
            AntiAliasing::Enabled,
        );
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
        paint_layout(scene, &layout, Affine::translate((left, top)));
    });
}

/// Draw a laid-out line of text at `at` in the strip's text colour.
fn paint_layout<P: PaintScene>(scene: &mut P, layout: &parley::Layout<[u8; 4]>, at: Affine) {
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
}

/// A window renderer that paints the page through `R`, then the shell's marks over it.
pub struct ChromeRenderer<R> {
    inner: R,
    /// What to draw on the next frame; the shell sets it and asks for a redraw.
    pub state: ChromeState,
    /// The tabs the strip shows; the shell keeps it current.
    pub tabs: TabStrip,
    /// What the address field shows; the shell keeps it current. `None` draws no address row, as a
    /// renderer without the shell's chrome (a test's, say) had before the row existed.
    pub address: Option<AddressField>,
    pub dropdown: AddressDropdown,
    pub address_selection: Option<(usize, usize)>,
    width: u32,
}

impl<R> ChromeRenderer<R> {
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            state: ChromeState::default(),
            tabs: TabStrip::default(),
            address: None,
            dropdown: AddressDropdown::default(),
            address_selection: None,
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
            address,
            dropdown,
            address_selection,
            width,
        } = self;
        let now = Instant::now();
        inner.render(|scene| {
            draw_fn(scene);
            if let Some(field) = address {
                paint_address(
                    scene,
                    tabs,
                    field,
                    state.scale,
                    *width,
                    state.loading_since.is_some(),
                    *address_selection,
                );
            }
            paint_frame(scene, state, tabs, *width, now);
            dropdown.paint(scene, tabs, state.scale, *width);
        });
    }
}
