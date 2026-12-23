/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! meowrust: arrow keys, Home and End in a box that a page made editable. Upstream scrolls the page instead.

use std::iter;

use app_units::Au;
use embedder_traits::{EditingDirection, EditingMotion, ModifySelection};
use euclid::{Point2D, Rect, Size2D};
use js::context::JSContext;
use layout_api::ScrollContainerQueryFlags;
use script_bindings::codegen::GenericBindings::CharacterDataBinding::CharacterDataMethods;
use script_bindings::codegen::GenericBindings::DocumentBinding::DocumentMethods;
use script_bindings::codegen::GenericBindings::NodeBinding::NodeMethods;
use script_bindings::codegen::GenericBindings::SelectionBinding::SelectionMethods;
use script_bindings::codegen::GenericBindings::WindowBinding::ScrollBehavior;
use script_bindings::inheritance::Castable;
use script_bindings::root::DomRoot;
use servo_base::text::{RangeAny, Utf16CodeUnits, Utf32CodeUnits};
use servo_base::{Rope, RopeMovement};

use crate::dom::bindings::codegen::Bindings::ElementBinding::ScrollLogicalPosition;
use crate::dom::document::editing::EditingContext;
use crate::dom::iterators::ShadowIncluding;
use crate::dom::selection_range::RootedSelectionBoundary;
use crate::dom::types::{CharacterData, Element, HTMLBRElement, Text};
use crate::dom::window::scrolling_box::ScrollAxisState;
use crate::dom::{Document, Node, NodeTraits};

/// Where in the text the cursor stands, and where on the page that is.
struct Place {
    at: RootedSelectionBoundary,
    left: Au,
    top: Au,
    bottom: Au,
}

impl Place {
    /// Letters of different sizes on one line do not begin at the same height.
    fn is_on_line_of(&self, other: &Place) -> bool {
        let shared = self.bottom.min(other.bottom) - self.top.max(other.top);
        shared * 2 >= (self.bottom - self.top).min(other.bottom - other.top)
    }

    /// The end of one text and the start of the next, or two sides of white space that is not shown.
    fn looks_like(&self, other: &Place) -> bool {
        self.left == other.left && self.is_on_line_of(other)
    }

    /// shortcut: the left edge of the letter that follows, so in text that runs from right to left Up and Down can be a letter
    /// off; when someone writes Arabic or Hebrew here.
    fn new(cx: &mut JSContext, at: RootedSelectionBoundary) -> Option<Self> {
        let node = &at.container;
        let boxes = if node.is::<Text>() {
            let offset = Utf32CodeUnits(at.utf32_offset().0);
            let window = node.owner_window();
            let mut boxes =
                |end| window.text_boxes_query(cx, node, RangeAny::new(Some(offset), Some(end)));
            let mut letter = boxes(Utf32CodeUnits(offset.0 + 1));
            letter.retain(|letter| letter.size.width > Au(0));
            match letter.is_empty() {
                true => boxes(offset),
                false => letter,
            }
        } else {
            let line_break = node.children().nth(at.offset as usize);
            line_break
                .filter(|node| node.is::<HTMLBRElement>())?
                .border_boxes(cx)
        };
        let found = *boxes.first()?;
        Some(Self {
            at,
            left: found.min_x(),
            top: found.min_y(),
            bottom: found.max_y(),
        })
    }
}

fn amount(direction: EditingDirection) -> isize {
    match direction {
        EditingDirection::Forward => 1,
        EditingDirection::Backward => -1,
    }
}

/// The offset one letter or word on in the same text, `None` at its end.
fn move_in_text(
    at: &RootedSelectionBoundary,
    movement: RopeMovement,
    direction: EditingDirection,
) -> Option<RootedSelectionBoundary> {
    let text = Rope::new(at.container.downcast::<CharacterData>()?.Data().to_string());
    let index =
        text.utf8_offset_to_rope_index(text.utf16_offset_to_utf8_offset(Utf16CodeUnits(at.offset)));
    let offset = text
        .index_to_utf16_offset(text.move_by(index, movement, amount(direction)))
        .0;
    (offset != at.offset)
        .then(|| RootedSelectionBoundary::new_with_utf16_offset(at.container.clone(), offset))
}

/// Not so in a `<style>`, or between two tags where white space makes no line.
fn is_shown(cx: &mut JSContext, text: &Node) -> bool {
    let window = text.owner_window();
    !window
        .text_boxes_query(cx, text, RangeAny::full())
        .is_empty()
}

/// The nearest text or line break of the box before or after a place, not the one it is in. A text that is not shown is passed over
/// whole: letter by letter, a long one held the tab for minutes.
fn neighbour(
    cx: &mut JSContext,
    host: &Node,
    at: &RootedSelectionBoundary,
    direction: EditingDirection,
) -> Option<RootedSelectionBoundary> {
    let child = at.container.children().nth(at.offset as usize);
    let forward = matches!(direction, EditingDirection::Forward);
    let nodes: Box<dyn Iterator<Item = DomRoot<Node>>> = match child {
        _ if at.container.is::<Text>() && forward => {
            Box::new(at.container.following_nodes(host, ShadowIncluding::No))
        },
        _ if at.container.is::<Text>() => Box::new(at.container.preceding_nodes(host)),
        Some(child) if !forward => Box::new(child.preceding_nodes(host)),
        Some(child) if child.is::<HTMLBRElement>() => {
            Box::new(child.following_nodes(host, ShadowIncluding::No))
        },
        Some(child) => Box::new(
            iter::once(child.clone()).chain(child.following_nodes(host, ShadowIncluding::No)),
        ),
        // After the last child.
        None => match at.container.descending_last_children().last() {
            Some(last) if !forward => {
                Box::new(iter::once(last.clone()).chain(last.preceding_nodes(host)))
            },
            Some(last) => Box::new(last.following_nodes(host, ShadowIncluding::No)),
            None if forward => Box::new(at.container.following_nodes(host, ShadowIncluding::No)),
            None => Box::new(at.container.preceding_nodes(host)),
        },
    };
    for node in nodes {
        if !node.is_editable(cx) {
            continue;
        }
        if node.is::<Text>() {
            if !is_shown(cx, &node) {
                continue;
            }
            return Some(match direction {
                EditingDirection::Forward => RootedSelectionBoundary::start_of(&node),
                EditingDirection::Backward => RootedSelectionBoundary::end_of(&node),
            });
        }
        if node.is::<HTMLBRElement>() {
            let parent = node.GetParentNode()?;
            return Some(RootedSelectionBoundary::new_with_utf16_offset(
                parent,
                node.index(),
            ));
        }
    }
    None
}

/// The next place that looks like another one: white space that is not shown, and the seam between two texts, are passed over.
fn next_place(
    cx: &mut JSContext,
    host: &Node,
    from: &RootedSelectionBoundary,
    direction: EditingDirection,
) -> Option<Place> {
    let here = Place::new(cx, from.clone());
    let mut at = from.clone();
    loop {
        at = move_in_text(&at, RopeMovement::Grapheme, direction)
            .or_else(|| neighbour(cx, host, &at, direction))?;
        let Some(place) = Place::new(cx, at.clone()) else {
            continue;
        };
        if here.as_ref().is_some_and(|here| here.looks_like(&place)) {
            continue;
        }
        // Between two texts the cursor belongs to the first one: what is typed there looks like the letter before.
        if matches!(direction, EditingDirection::Backward) &&
            at.offset == 0 &&
            let Some(before) = neighbour(cx, host, &at, direction) &&
            let Some(before) = Place::new(cx, before) &&
            before.looks_like(&place)
        {
            return Some(before);
        }
        return Some(place);
    }
}

fn next_word(
    cx: &mut JSContext,
    host: &Node,
    from: &RootedSelectionBoundary,
    direction: EditingDirection,
) -> Option<Place> {
    let here = Place::new(cx, from.clone());
    let mut at = from.clone();
    loop {
        if let Some(moved) = move_in_text(&at, RopeMovement::Word, direction) {
            // Only white space up to the end of this text: the word is in the next one.
            let text = moved
                .container
                .downcast::<CharacterData>()?
                .Data()
                .to_string();
            let (from, to) = (at.offset.min(moved.offset), at.offset.max(moved.offset));
            let passed = text
                .encode_utf16()
                .skip(from as usize)
                .take((to - from) as usize);
            let is_blank =
                char::decode_utf16(passed).all(|letter| letter.is_ok_and(char::is_whitespace));
            at = moved;
            if !is_blank {
                return Place::new(cx, at);
            }
        }
        at = neighbour(cx, host, &at, direction)?;
        if let Some(place) = Place::new(cx, at.clone()) &&
            !here.as_ref().is_some_and(|here| here.is_on_line_of(&place))
        {
            return Some(place);
        }
    }
}

/// The place above or below. On the first and the last line, where the line begins or ends.
fn next_line(
    cx: &mut JSContext,
    host: &Node,
    from: &RootedSelectionBoundary,
    direction: EditingDirection,
    column: Option<Au>,
) -> Option<(Place, Au)> {
    let here = Place::new(cx, from.clone())?;
    let column = column.unwrap_or(here.left);
    let (mut end_of_line, mut nearest): (_, Option<Place>) = (None, None);
    let mut at = from.clone();
    while let Some(place) = next_place(cx, host, &at, direction) {
        at = place.at.clone();
        match &nearest {
            None if place.is_on_line_of(&here) => end_of_line = Some(place),
            Some(nearest) if !place.is_on_line_of(nearest) => break,
            Some(nearest) if (place.left - column).abs() >= (nearest.left - column).abs() => {},
            _ => nearest = Some(place),
        }
    }
    Some((nearest.or(end_of_line)?, column))
}

fn end_of_line(
    cx: &mut JSContext,
    host: &Node,
    from: &RootedSelectionBoundary,
    direction: EditingDirection,
) -> Option<Place> {
    let mut end: Option<Place> = Place::new(cx, from.clone());
    let mut at = from.clone();
    while let Some(place) = next_place(cx, host, &at, direction) &&
        end.as_ref().is_none_or(|end| end.is_on_line_of(&place))
    {
        at = place.at.clone();
        end = Some(place);
    }
    end
}

impl Document {
    /// False if no cursor stands in an editable box: the key is then the page's, to scroll with.
    pub(crate) fn move_cursor(
        &self,
        cx: &mut JSContext,
        direction: EditingDirection,
        motion: EditingMotion,
        select: ModifySelection,
    ) -> bool {
        let Some(host) = EditingContext::editing_host(self, cx) else {
            return false;
        };
        let Some(selection) = self.GetSelection(cx) else {
            return false;
        };
        let Some(container) = selection.GetFocusNode(cx) else {
            return false;
        };
        let from =
            RootedSelectionBoundary::new_with_utf16_offset(container, selection.FocusOffset(cx));
        let select = matches!(select, ModifySelection::Yes);
        // Up and down keep to the column they began in, also past shorter lines.
        let column = selection.cursor_column(&from);
        let is_seen = match from.container.is::<Text>() {
            true => is_shown(cx, &from.container),
            false => Place::new(cx, from.clone()).is_some(),
        };
        // Between two paragraphs it is seen at the start of the next one, and behind the last one at its end.
        let from = match is_seen {
            true => from,
            false => neighbour(cx, &host, &from, EditingDirection::Forward)
                .or_else(|| neighbour(cx, &host, &from, EditingDirection::Backward))
                .unwrap_or(from),
        };
        let place = match motion {
            EditingMotion::Page | EditingMotion::DocumentStartOrEnd => return false,
            EditingMotion::Line => {
                let found = next_line(cx, &host, &from, direction, column);
                found.map(|(place, column)| {
                    selection.set_cursor_column(cx.no_gc(), &place.at, column);
                    place
                })
            },
            EditingMotion::LineStartOrEnd => end_of_line(cx, &host, &from, direction),
            // As in fields: what was selected is left at the side the key points to.
            _ if !select && !selection.collapsed() => {
                let _ = match direction {
                    EditingDirection::Forward => selection.CollapseToEnd(cx),
                    EditingDirection::Backward => selection.CollapseToStart(cx),
                };
                self.scroll_to_cursor(cx);
                return true;
            },
            EditingMotion::Word => next_word(cx, &host, &from, direction),
            EditingMotion::Character | EditingMotion::Grapheme => {
                next_place(cx, &host, &from, direction)
            },
        };
        if let Some(place) = place {
            let _ = match select {
                true => selection.Extend(cx, &place.at.container, place.at.offset),
                false => selection.Collapse(cx, Some(&place.at.container), place.at.offset),
            };
        }
        self.scroll_to_cursor(cx);
        true
    }

    /// The box and the page follow the cursor, just as far as it takes to see it.
    pub(crate) fn scroll_to_cursor(&self, cx: &mut JSContext) {
        let Some(selection) = self.GetSelection(cx) else {
            return;
        };
        let Some(node) = selection.GetFocusNode(cx) else {
            return;
        };
        let Some(element) = node
            .inclusive_ancestors(ShadowIncluding::No)
            .find_map(DomRoot::downcast::<Element>)
        else {
            return;
        };
        let at = RootedSelectionBoundary::new_with_utf16_offset(node, selection.FocusOffset(cx));
        let cursor = |cx: &mut JSContext| {
            let place = Place::new(cx, at.clone())?;
            let size = Size2D::new(Au::from_px(1), place.bottom - place.top);
            Some(Rect::new(Point2D::new(place.left, place.top), size))
        };
        let nearest = ScrollAxisState::new_always_scroll_position(ScrollLogicalPosition::Nearest);
        // The element's own scrolling box first: `scroll_into_view_with_options` begins with the one around it.
        if let Some(own) = element.scrolling_box(cx, ScrollContainerQueryFlags::Inclusive) &&
            own.node() == element.upcast::<Node>() &&
            let Some(cursor) = cursor(cx)
        {
            let position = own.determine_scroll_into_view_position(cx, nearest, nearest, cursor);
            if position != own.scroll_position(cx) {
                own.scroll_to(cx, position, ScrollBehavior::Auto);
            }
        }
        let Some(cursor) = cursor(cx) else {
            return;
        };
        let content = element
            .upcast::<Node>()
            .content_box(cx)
            .unwrap_or_default();
        element.scroll_into_view_with_options(
            cx,
            ScrollBehavior::Auto,
            nearest,
            nearest,
            None,
            Some(cursor.translate(-content.origin.to_vector())),
        );
    }
}
