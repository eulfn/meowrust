//! Find in page (D605): the row under the tabs, and what it asks the page. Ours, not servoshell's.

use std::cell::Cell;
use std::mem;
use std::rc::Rc;

use egui::{Id, Key, Panel, TextEdit, Ui};
use servo::{JSValue, WebView, WebViewId};
use url::Url;

use crate::desktop::gui::select_all;

/// A single letter on a long page is found a million times.
const MOST: u32 = 10_000;

#[derive(Default)]
pub(crate) struct Find {
    page: Option<(WebViewId, Url)>,
    text: String,
    /// Which match is selected, and how many there are. The page says so when it gets to it.
    answer: Rc<Cell<Option<(u32, u32)>>>,
    pub(crate) take_keyboard: bool,
}

/// A script that selects the match `step` further on (`find.js`). Its value is `[which one, of how many]`.
pub fn question(text: &str, step: i8) -> String {
    let text = serde_json::Value::from(text); // JSON's strings are a script's too
    format!("(\n{})({text}, {step}, {MOST})", include_str!("find.js"))
}

fn says(answer: Option<(u32, u32)>) -> String {
    match answer {
        None => String::new(),
        Some((_, 0)) => "Not found".to_owned(),
        Some((which, MOST)) => format!("{which} of {MOST} or more"),
        Some((which, of)) => format!("{which} of {of}"),
    }
}

/// Draws the row while it is open, and gives its lower edge. `answered` is called later, when the page has.
pub(crate) fn show(
    ui: &mut Ui,
    open: &mut Option<Find>,
    page: Option<(WebView, Url)>,
    answered: impl FnOnce() + 'static,
) -> Option<f32> {
    let find = open.as_mut()?;
    let now = page.as_ref().map(|(tab, url)| (tab.id(), url.clone()));
    let same_tab = |(tab, _): &(WebViewId, Url)| Some(*tab) == now.as_ref().map(|now| now.0);
    if !find.page.as_ref().is_none_or(same_tab) {
        *open = None;
        return None;
    }
    if find.page != now {
        find.page = now;
        find.answer.set(None);
    }

    let (mut step, mut close) = (None, false);
    let row = Panel::top("find").show_inside(ui, |ui| {
        ui.horizontal(|ui| {
            let field = TextEdit::singleline(&mut find.text)
                .id(Id::new("find_input"))
                .hint_text("Find in page");
            let field = ui.add(field.desired_width(260.0));
            if mem::take(&mut find.take_keyboard) {
                field.request_focus();
                select_all(&field, &find.text);
            }
            if field.changed() {
                step = Some(0);
            }
            if field.lost_focus() {
                let (enter, escape, shift) = ui.input(|input| {
                    let pressed = |key| input.key_pressed(key);
                    (
                        pressed(Key::Enter),
                        pressed(Key::Escape),
                        input.modifiers.shift,
                    )
                });
                if enter {
                    step = Some(if shift { -1 } else { 1 });
                    field.request_focus();
                }
                close = escape;
            }
            if ui.button("Previous").on_hover_text("Shift+Enter").clicked() {
                step = Some(-1);
            }
            if ui.button("Next").on_hover_text("Enter").clicked() {
                step = Some(1);
            }
            close |= ui.button("X").on_hover_text("Close (Escape)").clicked();
            if !find.text.is_empty() {
                ui.label(says(find.answer.get()));
            }
        });
    });
    if let (Some(step), Some((tab, _)), false) = (step, page, find.text.is_empty()) {
        let answer = find.answer.clone();
        tab.evaluate_javascript(question(&find.text, step), move |said| {
            // Only numbers: a page can give another answer than the script would, and it stands in the browser's own row.
            let numbers = match said.as_ref() {
                Ok(JSValue::Array(said)) => match said[..] {
                    [JSValue::Number(which), JSValue::Number(of)] => (which as u32, of as u32),
                    _ => (0, 0),
                },
                _ => (0, 0),
            };
            answer.set(Some(numbers));
            answered();
        });
    }
    if close {
        *open = None;
    }
    Some(row.response.rect.max.y)
}

#[test]
fn the_row_says_which_match_it_is() {
    assert_eq!(says(None), "");
    assert_eq!(says(Some((0, 0))), "Not found");
    assert_eq!(says(Some((3, 12))), "3 of 12");
    assert_eq!(says(Some((1, MOST))), "1 of 10000 or more");
}
