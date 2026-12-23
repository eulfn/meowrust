/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! meowrust: undo and redo in the boxes that a page made editable. Upstream has neither.
//!
//! While a command runs, each change of the DOM is written down, as a `MutationObserver` is told of it. Undo takes them back, the
//! last one first, and what that changes is written down too: it is the step forward again.

use std::cell::LazyCell;
use std::mem;

use html5ever::{LocalName, Namespace};
use js::context::JSContext;
use rustc_hash::FxHashMap;
use script_bindings::cell::DomRefCell;
use script_bindings::codegen::GenericBindings::CharacterDataBinding::CharacterDataMethods;
use script_bindings::codegen::GenericBindings::DocumentBinding::DocumentMethods;
use script_bindings::codegen::GenericBindings::NodeBinding::NodeMethods;
use script_bindings::codegen::GenericBindings::SelectionBinding::SelectionMethods;
use script_bindings::inheritance::Castable;
use script_bindings::root::{Dom, DomRoot};
use style::attr::AttrValue;

use crate::dom::bindings::str::DOMString;
use crate::dom::event::inputevent::InputEventFlags;
use crate::dom::execcommand::basecommand::CommandName;
use crate::dom::execcommand::execcommands::CommandSource;
use crate::dom::mutationobserver::Mutation;
use crate::dom::node::focus::FocusTrigger;
use crate::dom::selection_range::{RootedSelectionBoundary, SelectionBoundary};
use crate::dom::types::{CharacterData, Element};
use crate::dom::{Document, Node};

#[derive(JSTraceable)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
enum Change {
    /// At this place `old` became `new`. While the command runs: the whole text before it.
    Text {
        node: Dom<Node>,
        offset: u32,
        old: String,
        new: String,
    },
    Attribute {
        element: Dom<Node>,
        #[no_trace]
        name: LocalName,
        #[no_trace]
        namespace: Namespace,
        #[no_trace]
        old: Option<AttrValue>,
    },
    Children {
        parent: Dom<Node>,
        added: Vec<Dom<Node>>,
        removed: Vec<Dom<Node>>,
        previous: Option<Dom<Node>>,
        next: Option<Dom<Node>>,
    },
}

/// A key that is pressed again and again makes one step, word by word as in fields.
#[derive(Clone, Copy, JSTraceable, PartialEq)]
pub(crate) enum Typed {
    Space,
    Letter,
    Deletion,
    /// Backspace at the start of a text or Delete at its end: the last of its step, as in other browsers.
    Join,
}

#[derive(JSTraceable)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct Step {
    host: Dom<Node>,
    changes: Vec<Change>,
    /// Where the selection began and ended, before the step and after it.
    before: Option<[SelectionBoundary; 2]>,
    after: Option<[SelectionBoundary; 2]>,
    typed: Option<Typed>,
}

#[derive(Default, JSTraceable)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
pub(crate) struct EditHistory {
    back: DomRefCell<Vec<Step>>,
    forward: DomRefCell<Vec<Step>>,
    recording: DomRefCell<Option<Vec<Change>>>,
    /// The step that is taken back just now.
    playing: DomRefCell<Option<Step>>,
}

fn is_child_of(node: &Node, parent: &Node) -> bool {
    node.GetParentNode().is_some_and(|found| &*found == parent)
}

impl Change {
    /// False if the page has changed this place since: what it put there stays.
    fn take_back(&self, cx: &mut JSContext) -> bool {
        match self {
            Change::Text {
                node,
                offset,
                old,
                new,
            } => {
                let Some(text) = node.downcast::<CharacterData>() else {
                    return false;
                };
                let length = new.encode_utf16().count() as u32;
                let found = text.SubstringData(*offset, length);
                found.is_ok_and(|found| *found.str() == **new) &&
                    text.ReplaceData(cx, *offset, length, DOMString::from(old.as_str()))
                        .is_ok()
            },
            Change::Attribute {
                element,
                name,
                namespace,
                old,
            } => {
                let Some(element) = element.downcast::<Element>() else {
                    return false;
                };
                match old {
                    Some(old) => element.set_attribute_with_namespace(
                        cx,
                        name.clone(),
                        old.clone(),
                        name.clone(),
                        namespace.clone(),
                        None,
                    ),
                    None => {
                        element.remove_attribute(cx, namespace, name);
                    },
                }
                true
            },
            Change::Children {
                parent,
                added,
                removed,
                previous,
                next,
            } => {
                if !added.iter().all(|node| is_child_of(node, parent)) {
                    return false;
                }
                for node in added {
                    node.remove_self(cx);
                }
                let after_previous = match previous {
                    Some(previous) if !is_child_of(previous, parent) => return false,
                    Some(previous) => previous.GetNextSibling(),
                    None => parent.GetFirstChild(),
                };
                after_previous.as_deref() == next.as_deref() &&
                    removed.iter().all(|node| node.GetParentNode().is_none()) &&
                    removed
                        .iter()
                        .all(|node| parent.InsertBefore(cx, node, next.as_deref()).is_ok())
            },
        }
    }
}

/// The part of a text that changed, and where it begins.
fn difference(old: &str, new: &str) -> (u32, String, String) {
    fn same<'a>(pairs: impl Iterator<Item = (char, char)> + 'a) -> usize {
        let same = pairs.take_while(|(old, new)| old == new);
        same.map(|(letter, _)| letter.len_utf8()).sum()
    }
    let start = same(old.chars().zip(new.chars()));
    let offset = old[..start].encode_utf16().count() as u32;
    let (old, new) = (&old[start..], &new[start..]);
    let end = same(old.chars().rev().zip(new.chars().rev()));
    let part = |text: &str| text[..text.len() - end].to_owned();
    (offset, part(old), part(new))
}

impl EditHistory {
    /// shortcut: nodes that were removed count as nothing; count them when a page keeps large ones here.
    const STEPS: usize = 200;
    const BYTES: usize = 4 << 20;

    /// False while a command runs already: what one inside it changes belongs to its step.
    fn begin(&self) -> bool {
        let mut recording = self.recording.borrow_mut();
        let begins = recording.is_none();
        recording.get_or_insert_default();
        begins
    }

    #[cfg_attr(crown, expect(crown::unrooted_must_root))]
    fn end(&self) -> Vec<Change> {
        let mut changes = self.recording.borrow_mut().take().unwrap_or_default();
        // A text became what the next change of it began with, and in the end what it is now.
        let mut later: FxHashMap<*const Node, String> = FxHashMap::default();
        for change in changes.iter_mut().rev() {
            if let Change::Text {
                node,
                offset,
                old,
                new,
            } = change
            {
                let node: &Node = node;
                let whole = mem::take(old);
                let became = later.remove(&(node as *const Node)).unwrap_or_else(|| {
                    let text = node.downcast::<CharacterData>();
                    text.map(|text| text.data().clone()).unwrap_or_default()
                });
                (*offset, *old, *new) = difference(&whole, &became);
                later.insert(node, whole);
            }
        }
        changes.retain(|change| !matches!(change, Change::Text { old, new, .. } if old == new));
        changes
    }

    /// Before the text of a node changes, and after any other change.
    pub(crate) fn note<'a, F>(&self, target: &Node, mutation: &LazyCell<Mutation<'a>, F>)
    where
        F: FnOnce() -> Mutation<'a>,
    {
        let mut recording = self.recording.borrow_mut();
        let Some(changes) = recording.as_mut() else {
            return;
        };
        let nodes = |nodes: &Option<&[&Node]>| {
            let nodes = nodes.unwrap_or_default().iter();
            nodes.map(|node| Dom::from_ref(*node)).collect()
        };
        changes.push(match &**mutation {
            Mutation::CharacterData { old_value } => {
                // Letters are put in one by one: the text before the first of them is enough.
                let known = changes.iter().rev().map_while(|change| match change {
                    Change::Text { node, .. } => Some(&**node == target),
                    _ => None,
                });
                if known.into_iter().any(|same| same) {
                    return;
                }
                Change::Text {
                    node: Dom::from_ref(target),
                    offset: 0,
                    old: String::clone(old_value),
                    new: String::new(),
                }
            },
            Mutation::Attribute {
                name,
                namespace,
                old_value,
            } => Change::Attribute {
                element: Dom::from_ref(target),
                name: name.clone(),
                namespace: namespace.clone(),
                old: old_value.cloned(),
            },
            Mutation::ChildList {
                added,
                removed,
                prev,
                next,
            } => Change::Children {
                parent: Dom::from_ref(target),
                added: nodes(added),
                removed: nodes(removed),
                previous: prev.map(Dom::from_ref),
                next: next.map(Dom::from_ref),
            },
        });
    }

    #[cfg_attr(crown, expect(crown::unrooted_must_root))]
    fn add(&self, step: Step) {
        self.forward.borrow_mut().clear();
        let mut back = self.back.borrow_mut();
        let goes_on = |last: &Step| {
            let same_kind = match step.typed {
                Some(Typed::Letter) => matches!(last.typed, Some(Typed::Letter | Typed::Space)),
                Some(Typed::Deletion | Typed::Join) => last.typed == Some(Typed::Deletion),
                _ => false,
            };
            same_kind && last.host == step.host && last.after == step.before
        };
        match back.last_mut() {
            Some(last) if goes_on(last) => {
                last.changes.extend(step.changes);
                last.after = step.after;
                last.typed = step.typed;
            },
            _ => back.push(step),
        }
        let mut bytes = 0;
        let kept = back.iter().rev().take(Self::STEPS).take_while(|step| {
            for change in &step.changes {
                if let Change::Text { old, new, .. } = change {
                    bytes += old.len() + new.len();
                }
            }
            bytes <= Self::BYTES
        });
        let too_old = back.len() - kept.count();
        back.drain(..too_old);
    }

    /// The box of the next step. Those of boxes that are gone are dropped.
    fn next_host(&self, redo: bool) -> Option<DomRoot<Node>> {
        if self.recording.borrow().is_some() {
            return None;
        }
        let mut steps = if redo { &self.forward } else { &self.back }.borrow_mut();
        while steps.last().is_some_and(|step| !step.host.is_connected()) {
            steps.pop();
        }
        steps.last().map(|step| step.host.as_rooted())
    }
}

fn traced(selection: &Option<[RootedSelectionBoundary; 2]>) -> Option<[SelectionBoundary; 2]> {
    let selection = selection.as_ref()?;
    Some(
        selection
            .each_ref()
            .map(|end| SelectionBoundary::new(&end.container, end.offset)),
    )
}

impl Document {
    fn anchor_and_focus(&self, cx: &mut JSContext) -> Option<[RootedSelectionBoundary; 2]> {
        let selection = self.GetSelection(cx)?;
        let (anchor, focus) = (selection.GetAnchorNode(cx)?, selection.GetFocusNode(cx)?);
        Some([
            RootedSelectionBoundary::new_with_utf16_offset(anchor, selection.AnchorOffset(cx)),
            RootedSelectionBoundary::new_with_utf16_offset(focus, selection.FocusOffset(cx)),
        ])
    }

    /// Runs a command in the box `host`, as a step that can be undone.
    #[cfg_attr(crown, expect(crown::unrooted_must_root))]
    pub(crate) fn run_as_step(
        &self,
        cx: &mut JSContext,
        host: &Node,
        typed: Option<Typed>,
        command: impl FnOnce(&mut JSContext) -> bool,
    ) -> bool {
        let before = self.anchor_and_focus(cx);
        if !self.edit_history().begin() {
            return command(cx);
        }
        let result = command(cx);
        let after = self.anchor_and_focus(cx);
        let changes = self.edit_history().end();
        if !changes.is_empty() {
            self.edit_history().add(Step {
                host: Dom::from_ref(host),
                changes,
                before: traced(&before),
                after: traced(&after),
                typed,
            });
        }
        result
    }

    pub(crate) fn can_undo_edit(&self, redo: bool) -> bool {
        self.edit_history().next_host(redo).is_some()
    }

    /// One step back or forward, in the box it was made in. False if there is none.
    #[cfg_attr(crown, expect(crown::unrooted_must_root))]
    pub(crate) fn undo_edit(&self, cx: &mut JSContext, redo: bool, source: CommandSource) -> bool {
        let history = self.edit_history();
        let Some(mut host) = history.next_host(redo) else {
            return false;
        };
        let command = if redo {
            CommandName::Redo
        } else {
            CommandName::Undo
        };
        let nothing = DOMString::new();
        if source != CommandSource::Script {
            let flags = InputEventFlags::BUBBLES | InputEventFlags::CANCELABLE;
            let event = atom!("beforeinput");
            if !self.fire_input_event(cx, &host, event, flags, command, &nothing, source) {
                return true;
            }
            // The page may have edited meanwhile.
            let Some(next) = history.next_host(redo) else {
                return true;
            };
            host = next;
        }

        let (from, to) = match redo {
            true => (&history.forward, &history.back),
            false => (&history.back, &history.forward),
        };
        let step = from.borrow_mut().pop();
        let cursor = step.as_ref().and_then(|step| {
            let cursor = if redo { &step.after } else { &step.before };
            Some(cursor.as_ref()?.each_ref().map(SelectionBoundary::rooted))
        });
        *history.playing.borrow_mut() = step;
        let mut play = || {
            history.begin();
            let playing = history.playing.borrow();
            let mut changes = playing.iter().flat_map(|step| step.changes.iter().rev());
            changes.all(|change| change.take_back(cx))
        };
        let whole = play();
        let changes = history.end();
        if !whole {
            // The page has changed what the step was about. Rather nothing than half of it.
            if let Some(step) = history.playing.borrow_mut().as_mut() {
                step.changes = changes;
            }
            play();
            history.end();
            history.playing.borrow_mut().take();
            history.back.borrow_mut().clear();
            history.forward.borrow_mut().clear();
            return true;
        }
        if let Some(step) = history.playing.borrow_mut().take() {
            to.borrow_mut().push(Step {
                changes,
                typed: None,
                ..step
            });
        }
        // What is typed next is a step of its own.
        if let Some(last) = history.back.borrow_mut().last_mut() {
            last.typed = None;
        }

        host.run_the_focusing_steps(cx, None, FocusTrigger::Script);
        if let (Some([anchor, focus]), Some(selection)) = (cursor, self.GetSelection(cx)) {
            selection.set_anchor_and_focus(cx, &anchor, &focus);
        }
        let flags = InputEventFlags::BUBBLES;
        self.fire_input_event(cx, &host, atom!("input"), flags, command, &nothing, source);
        if source != CommandSource::Script {
            self.scroll_to_cursor(cx);
        }
        true
    }
}
