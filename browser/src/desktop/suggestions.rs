//! The list under the address row while someone types: matches from the history and the bookmarks, read from the user's own
//! files. Ours, not servoshell's.

use egui::{Area, Button, Frame, Id, Key, Modifiers, Order, Pos2, Rect, Response, Ui};
use meow_profile::store::Store;

use crate::desktop::gui::truncate_with_ellipsis;

const MOST: usize = 6;

pub(crate) struct Suggestions {
    /// Addresses with their titles.
    found: Vec<(String, String)>,
    picked: Option<usize>,
    /// Where the list is on the screen.
    area: Rect,
}

impl Default for Suggestions {
    fn default() -> Self {
        Self {
            found: Vec::new(),
            picked: None,
            area: Rect::NOTHING,
        }
    }
}

impl Suggestions {
    pub(crate) fn look_up(&mut self, typed: &str) {
        self.clear();
        let found = Store::new().suggestions(typed, MOST).into_iter();
        self.found = found
            .map(|found| (found.entry.url, found.entry.title))
            .collect();
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn covers(&self, x: f32, y: f32) -> bool {
        self.area.contains(Pos2::new(x, y))
    }

    /// What Enter opens. Sites choose their titles and addresses, so none is taken that the user did not pick.
    pub(crate) fn answer(&mut self, typed: &str) -> String {
        let picked = self.picked.map(|index| self.found.swap_remove(index).0);
        self.clear();
        picked.unwrap_or_else(|| typed.to_owned())
    }

    /// Up and down go through the list and, between its ends, back to what was typed. Comes before the text field, which
    /// would move its cursor.
    pub(crate) fn take_arrows(&mut self, ui: &Ui) {
        if self.found.is_empty() {
            return;
        }
        for (key, by) in [(Key::ArrowDown, 1), (Key::ArrowUp, self.found.len())] {
            if ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                self.step(by);
            }
        }
    }

    fn step(&mut self, by: usize) {
        let places = self.found.len() + 1;
        let place = self.picked.map_or(0, |index| index + 1);
        self.picked = ((place + by) % places).checked_sub(1);
    }

    /// Draws the list under `row` and gives the address that was clicked.
    pub(crate) fn show(&mut self, row: &Response) -> Option<String> {
        if self.found.is_empty() {
            return None;
        }
        let mut clicked = None;
        let list = Area::new(Id::new("suggestions"))
            .order(Order::Foreground)
            .fixed_pos(row.rect.left_bottom())
            .show(&row.ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(row.rect.width() - 2.0 * ui.spacing().menu_margin.leftf());
                    ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                        for (index, (url, title)) in self.found.iter().enumerate() {
                            let text = format!("{}   {title}", truncate_with_ellipsis(url, 70));
                            let line = Button::selectable(self.picked == Some(index), text);
                            if ui.add(line.truncate()).clicked() {
                                clicked = Some(url.clone());
                            }
                        }
                    });
                });
            });
        self.area = list.response.rect;
        // A click on the list takes the keyboard from the row before it is a click.
        // The window sends the page every click beside `area`, and egui would count a near miss as a hit.
        let pointer = row.ctx.pointer_latest_pos();
        let on_list = pointer.is_some_and(|pointer| self.area.contains(pointer));
        if clicked.is_some() || !(row.has_focus() || on_list) {
            self.clear();
        }
        clicked
    }
}

#[test]
fn enter_opens_what_was_typed_unless_a_match_was_picked() {
    let after = |steps: &[usize]| {
        let entry = |url: &str| (url.to_owned(), String::new());
        let mut list = Suggestions {
            found: vec![entry("https://a.test/"), entry("https://b.test/")],
            ..Default::default()
        };
        for by in steps {
            list.step(*by);
        }
        list.answer("typed")
    };
    let (down, up) = (1, 2);
    assert_eq!(after(&[]), "typed");
    assert_eq!(after(&[down]), "https://a.test/");
    assert_eq!(after(&[down, down]), "https://b.test/");
    assert_eq!(after(&[down, down, down]), "typed");
    assert_eq!(after(&[up]), "https://b.test/");
    assert_eq!(after(&[down, up]), "typed");
}
