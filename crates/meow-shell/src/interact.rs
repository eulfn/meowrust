//! M4/M5: link clicks, form submits and keyboard scrolling, window-free. `main.rs` drains
//! `LinkNav::take` on the event loop and applies `scroll_for_key` to the document.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use blitz_dom::{
    BaseDocument, Document, NodeId,
    traversal::{AncestorTraverser, TreeTraverser},
};
use blitz_traits::events::{BlitzPointerEvent, UiEvent, UiEventData};
use blitz_traits::navigation::{NavigationOptions, NavigationProvider};
use blitz_traits::net::{Body, Entry, EntryValue, FormData, Method};
use meow_nav::Url;
use winit::keyboard::KeyCode;

use crate::nav::{Download, MAX_URL_BYTES};

/// Line step of the arrow keys, in CSS px.
pub(crate) const LINE_PX: f64 = 40.0;

/// The default form encoding; a form's `enctype` overrides it.
const URLENCODED: &str = "application/x-www-form-urlencoded";
const MULTIPART: &str = "multipart/form-data";
const TEXT_PLAIN: &str = "text/plain";

thread_local! {
    /// The form data collected for the submit blitz-dom is about to queue. Its own entry list omits
    /// `<select>` and every submit control (both are TODOs in `construct_entry_list`), so the shell
    /// walks the DOM instead (D70). The snapshot is taken from the very event that dispatches the
    /// submit, on the event loop's thread, and is consumed by the one navigation that follows it:
    /// `navigate_to` always takes it, so no submit can leak into a later navigation.
    static FORM_SNAPSHOT: RefCell<Option<FormData>> = const { RefCell::new(None) };
    /// The target of that same submit, when it asks for a background tab. Blitz's
    /// `NavigationOptions` has no target, so the shell reads it from the form before the event
    /// reaches Blitz and carries it on the request.
    static FORM_NEW_TAB: Cell<bool> = const { Cell::new(false) };
    /// The `target=_blank` link whose click is being dispatched: the navigation that click's own
    /// default action queues opens behind the active tab (`NavRequest::new_tab`) instead of in place.
    /// Set only for the dispatch, and keyed to the click rather than to a URL: Blitz reads the
    /// element's `href` when it performs the default action, after the page's listeners, so a listener
    /// that rewrites the link still gets the tab (review of 048ecee, "the mark compares URLs"), while
    /// a listener's own script navigation carries the script mark and never takes this one.
    static BLANK_CLICK: Cell<bool> = const { Cell::new(false) };
    /// The files the user chose for each file input, keyed by (document id, input), on the window
    /// thread that owns the documents (A file input asks the user for its files). Only the picker and
    /// the address-field prompt write here; a page has no way in, so it can never name a file.
    // bounded: one entry per file input the user chose for, each at most `MAX_CHOSEN_FILES` paths;
    // a document's entries leave with it (`forget_chosen_files`).
    static CHOSEN_FILES: RefCell<HashMap<(usize, NodeId), Vec<PathBuf>>> = RefCell::new(HashMap::new());
}

/// Keep `files` as what the file input `input` of document `doc_id` sends.
pub fn set_chosen_files(doc_id: usize, input: NodeId, files: Vec<PathBuf>) {
    CHOSEN_FILES.with(|chosen| chosen.borrow_mut().insert((doc_id, input), files));
}

/// The files the user chose for `input`, if any.
pub fn chosen_files(doc_id: usize, input: NodeId) -> Vec<PathBuf> {
    CHOSEN_FILES.with(|chosen| {
        chosen
            .borrow()
            .get(&(doc_id, input))
            .cloned()
            .unwrap_or_default()
    })
}

/// Drop every choice made in document `doc_id`, when it goes.
pub fn forget_chosen_files(doc_id: usize) {
    CHOSEN_FILES.with(|chosen| chosen.borrow_mut().retain(|(doc, _), _| *doc != doc_id));
}

/// Dispatch `click` as the click of a `target=_blank` link: the one navigation Blitz's default action
/// queues for it opens behind the active tab. The page's listeners run inside `click` (they may
/// `preventDefault`, which skips that default action and opens no tab).
pub fn blank_click(click: impl FnOnce()) {
    BLANK_CLICK.with(|mark| mark.set(true));
    click();
    BLANK_CLICK.with(|mark| mark.set(false));
}

/// Whether the click being dispatched is a `target=_blank` link's own (see [`blank_click`]).
fn blank_click_is_active() -> bool {
    BLANK_CLICK.with(Cell::get)
}

/// Snapshot the form that owns `node`, taken before the event reaches Blitz. A node outside a form
/// leaves no snapshot, and `navigate_to` then keeps Blitz's own entries, which is what a link or a
/// script navigation has anyway. `click` is the pointer's page coordinates when a click caused the
/// submit, so a clicked `<input type=image>` can report where it was hit (M5).
///
/// A click on a `<label>` is the click on the submit control the label stands for (R7), so the walk
/// Blitz takes — up from the node, hopping through a label to its bound input — is what resolves the
/// submitter: a label in one form that names a control in another sends that other form's fields.
pub fn snapshot_form(doc: &BaseDocument, node: NodeId, click: Option<(f32, f32)>) {
    let submitter = clicked_submit_control(doc, node).unwrap_or(node);
    let entries = form_entries(doc, submitter, click);
    FORM_SNAPSHOT.with(|slot| *slot.borrow_mut() = entries);
    FORM_NEW_TAB.with(|slot| slot.set(form_targets_new_tab(doc, submitter)));
}

/// A submit's target: `formtarget` on the clicked control wins over the form's `target`. A browser
/// reuses the window a named target names; this one has no named windows, so every target that is not
/// `_self` or `_top` (trimmed, case-insensitively, as a link's target is) asks for a background tab.
/// An empty target or none stays in place. A click on a link inside a form is not a submit, so it
/// carries no target from that form.
fn form_targets_new_tab(doc: &BaseDocument, submitter: NodeId) -> bool {
    let control = std::iter::once(submitter)
        .chain(AncestorTraverser::new(doc, submitter))
        .find(|id| is_submit_control(doc, *id));
    if control.is_none() && !is_text_field(doc, submitter) {
        return false;
    }
    let Some(form) = form_owner(doc, submitter) else {
        return false;
    };
    control
        .and_then(|id| attr(doc, id, "formtarget"))
        .or_else(|| attr(doc, form, "target"))
        .is_some_and(target_is_new_tab)
}

/// Whether a `target` asks for a background tab: anything that is not `_self` or `_top` (trimmed,
/// case-insensitively, as a link's target is) does. An empty target or none stays in place.
fn target_is_new_tab(target: &str) -> bool {
    let target = target.trim();
    !target.is_empty()
        && !target.eq_ignore_ascii_case("_self")
        && !target.eq_ignore_ascii_case("_top")
}

/// Whether a submit to `action` is allowed by the document's `form-action` policy: `None` (no policy)
/// allows every action. A refused one is named in one bounded stderr line, escaped like every other
/// page-derived string the shell prints, so a page cannot forge a line or fill the log with its URL.
pub fn form_action_allowed(
    doc: &BaseDocument,
    policy: Option<&meow_net::ScriptPolicy>,
    action: &Url,
) -> bool {
    let Some(policy) = policy else {
        return true;
    };
    if policy.allows_form_action(doc.base_url().as_str(), action.as_str()) {
        return true;
    }
    let named: String = meow_js::sanitize(action.as_str())
        .chars()
        .take(200)
        .collect();
    eprintln!("meow-shell: form submit to {named} refused by Content-Security-Policy form-action");
    false
}

/// The submit control Blitz's `handle_click` activates first for a click at `node`: walking up from the
/// node, the first submit control wins; the first `<label>` with a bound input hands the click to that
/// input (Blitz's `label_bound_input_element`), once — Blitz's own walk takes exactly one hop, so a
/// second `<label>` above that input is not followed here either.
fn clicked_submit_control(doc: &BaseDocument, node: NodeId) -> Option<NodeId> {
    submit_walk(doc, node, true)
}

fn submit_walk(doc: &BaseDocument, from: NodeId, follow_label: bool) -> Option<NodeId> {
    for id in std::iter::once(from).chain(AncestorTraverser::new(doc, from)) {
        if is_submit_control(doc, id) {
            return Some(id);
        }
        if follow_label
            && is_tag(doc, id, "label")
            && let Some(bound) = doc.label_bound_input_element(id).map(|node| node.id)
        {
            return submit_walk(doc, bound, false);
        }
    }
    None
}

/// Every submit control a click at `node` activates, in walk order: Blitz's `handle_click` submits
/// each one its walk meets and keeps going, so a control nested over another
/// (`<button><input type=submit>`) sends twice, and each action must pass the policy on its own. The
/// label hop is taken the same way; collecting a control twice cannot happen (a node is met once).
fn submit_controls(doc: &BaseDocument, node: NodeId) -> Vec<NodeId> {
    let mut controls = Vec::new();
    collect_submits(doc, node, true, &mut controls);
    controls
}

fn collect_submits(doc: &BaseDocument, from: NodeId, follow_label: bool, out: &mut Vec<NodeId>) {
    for id in std::iter::once(from).chain(AncestorTraverser::new(doc, from)) {
        if is_submit_control(doc, id) && !out.contains(&id) {
            out.push(id);
        }
        if follow_label
            && is_tag(doc, id, "label")
            && let Some(bound) = doc.label_bound_input_element(id).map(|node| node.id)
        {
            collect_submits(doc, bound, false, out);
        }
    }
}

/// The actions a click on `node` would submit to, one per submit control Blitz activates, resolved:
/// what the `form-action` check reads before Blitz's own submits run. Empty for every other click — a
/// link, or a click that submits nothing, is not a form action.
pub fn click_submit_actions(doc: &BaseDocument, node: NodeId) -> Vec<Url> {
    submit_controls(doc, node)
        .into_iter()
        .filter_map(|control| {
            let form = form_owner(doc, control)?;
            let action = attr(doc, control, "formaction")
                .or_else(|| attr(doc, form, "action"))
                .unwrap_or_default();
            doc.base_url().join(action).ok()
        })
        .collect()
}

/// The action Enter in `node` would submit to, resolved, when `node` is a single-line text field: its
/// form's `action`, which a field cannot override. `None` for any other node, so Enter that Blitz does
/// not treat as a submit is not held to the policy on its own.
pub fn enter_submit_action(doc: &BaseDocument, node: NodeId) -> Option<Url> {
    if !is_text_field(doc, node) {
        return None;
    }
    let form = form_owner(doc, node)?;
    let action = attr(doc, form, "action").unwrap_or_default();
    doc.base_url().join(action).ok()
}

/// Submit `form` with the submitter a `requestSubmit()` named, or with none for `form.submit()`: queued
/// while the engine held the document and played here on the event loop (D223). The data set and the
/// target are a clicked submit control's, including that control's `formaction`/`formmethod`/
/// `formenctype`/`formtarget` when there is one; `form.submit()` names none and fires no `submit`
/// event. Returns whether a navigation was queued: a node that has stopped being a form (removed
/// before the tick) sends nothing, and a submitter that no longer owns it is dropped rather than error.
pub fn queue_form_submit(
    doc: &BaseDocument,
    form: NodeId,
    submitter: Option<NodeId>,
    policy: Option<&meow_net::ScriptPolicy>,
) -> bool {
    let Some(node) = doc.get_node(form) else {
        return false;
    };
    if !node.flags.is_in_document() || !is_tag(doc, form, "form") {
        return false;
    }
    let submitter =
        submitter.filter(|id| is_submit_control(doc, *id) && form_owner(doc, *id) == Some(form));
    let own = |name: &str, form_name: &str| {
        submitter
            .and_then(|id| attr(doc, id, name))
            .or_else(|| attr(doc, form, form_name))
    };
    let action = own("formaction", "action").unwrap_or_default();
    let Ok(url) = doc.base_url().join(action) else {
        return false;
    };
    // Blitz's own submit drops a form whose action is a `file:` URL (it sends http(s), data and mailto
    // only); a scripted submit to one behaves the same, as `queue_file_form` does for a click.
    if url.scheme() == "file" {
        return false;
    }
    // The policy is the one the page was built with: a submit it does not allow sends nothing and
    // queues nothing, and the page stays where it is.
    if !form_action_allowed(doc, policy, &url) {
        return false;
    }
    // A form's method is GET unless it says `post`, as a browser reads it: `put`, `delete` or a typo is
    // sent as GET, with the query built as for `method=get` (Forms send an unknown method as GET).
    // `method=dialog` closes a dialog and navigates nowhere, as Blitz's own submit does.
    let method = own("formmethod", "method");
    if method.is_some_and(|m| m.eq_ignore_ascii_case("dialog")) {
        return false;
    }
    let post = method.is_some_and(|m| m.eq_ignore_ascii_case("post"));
    let content_type = own("formenctype", "enctype")
        .unwrap_or(URLENCODED)
        .to_owned();
    FORM_SNAPSHOT.with(|slot| *slot.borrow_mut() = Some(form_data(doc, form, None, submitter)));
    FORM_NEW_TAB.with(|slot| slot.set(own("formtarget", "target").is_some_and(target_is_new_tab)));
    let mut options = NavigationOptions::new(url, Some(content_type), doc.id());
    if post {
        options = options.set_method(Method::POST);
    }
    doc.navigation_provider.navigate_to(options);
    true
}

/// Whether `node` is a control whose click submits its form: a `<button>` of type submit (or none), an
/// `<input type=submit>` or `<input type=image>`.
fn is_submit_control(doc: &BaseDocument, node: NodeId) -> bool {
    let Some(el) = doc.get_node(node).and_then(|n| n.element_data()) else {
        return false;
    };
    match &*el.name.local {
        "button" => el.is_submit_button(),
        "input" => matches!(
            attr(doc, node, "type")
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("submit" | "image")
        ),
        _ => false,
    }
}

/// A single-line text field: Enter in one of these submits its form.
fn is_text_field(doc: &BaseDocument, node: NodeId) -> bool {
    is_tag(doc, node, "input")
        && matches!(
            attr(doc, node, "type")
                .map(str::to_ascii_lowercase)
                .as_deref(),
            None | Some("text" | "search" | "email" | "url" | "tel" | "password" | "number")
        )
}

/// Blitz's `submit_form` drops a form whose action is a `file:` URL (it sends http(s), data and
/// mailto only), so a form on a local page did nothing. This queues the navigation itself, through
/// the same provider and the same form snapshot an http form uses: a GET carries the query, a POST
/// reaches the shell, which refuses it with a page that says why (`Navigator::submit_next`). It acts
/// for a click on a submit control (`enter` false, `node` anywhere inside it) or Enter in a text field
/// (`enter` true), and returns whether it queued anything; a page that already prevented the submit
/// never gets here. Whether Enter submits at all is the caller's decision
/// ([`implicit_submission_blocked`]), so no second field count lives here.
pub fn queue_file_form(
    doc: &BaseDocument,
    node: NodeId,
    enter: bool,
    click: Option<(f32, f32)>,
) -> bool {
    let target = if enter {
        node
    } else {
        clicked_submit_control(doc, node).unwrap_or(node)
    };
    let control = if enter {
        Some(target).filter(|id| is_text_field(doc, *id))
    } else {
        std::iter::once(target)
            .chain(AncestorTraverser::new(doc, target))
            .find(|id| is_submit_control(doc, *id))
    };
    let Some(control) = control else {
        return false;
    };
    let Some(form) = form_owner(doc, control) else {
        return false;
    };
    let submitter = if enter { None } else { Some(control) };
    let own = |name: &str, form_name: &str| {
        submitter
            .and_then(|id| attr(doc, id, name))
            .or_else(|| attr(doc, form, form_name))
    };
    let action = own("formaction", "action").unwrap_or_default();
    let Ok(url) = doc.base_url().join(action) else {
        return false;
    };
    if url.scheme() != "file" {
        return false;
    }
    // A form's method is GET unless it says `post`, as a browser reads it: `put`, `delete` or a typo is
    // sent as GET, with the query built as for `method=get` (Forms send an unknown method as GET).
    // `method=dialog` closes a dialog and navigates nowhere, as Blitz's own submit does.
    let method = own("formmethod", "method");
    if method.is_some_and(|m| m.eq_ignore_ascii_case("dialog")) {
        return false;
    }
    let post = method.is_some_and(|m| m.eq_ignore_ascii_case("post"));
    let content_type = own("formenctype", "enctype")
        .unwrap_or(URLENCODED)
        .to_owned();
    snapshot_form(doc, control, click);
    let mut options = NavigationOptions::new(url, Some(content_type), doc.id());
    if post {
        options = options.set_method(Method::POST);
    }
    doc.navigation_provider.navigate_to(options);
    true
}

/// An event that cannot submit must not leave an earlier snapshot for a later navigation.
pub fn clear_form_snapshot() {
    FORM_SNAPSHOT.with(|slot| *slot.borrow_mut() = None);
    FORM_NEW_TAB.with(|slot| slot.set(false));
}

fn take_form_snapshot() -> Option<FormData> {
    FORM_SNAPSHOT.with(|slot| slot.borrow_mut().take())
}

fn take_form_new_tab() -> bool {
    FORM_NEW_TAB.with(|slot| slot.take())
}

/// An element's attribute, looked up the way the rest of this module does (no attribute macros).
fn attr<'a>(doc: &'a BaseDocument, node: NodeId, name: &str) -> Option<&'a str> {
    doc.get_node(node)?
        .element_data()?
        .attrs()
        .iter()
        .find(|a| &*a.name.local == name)
        .map(|a| &*a.value)
}

fn is_tag(doc: &BaseDocument, node: NodeId, tag: &str) -> bool {
    doc.get_node(node)
        .and_then(|n| n.element_data())
        .is_some_and(|el| &*el.name.local == tag)
}

/// The form a `form=` attribute names, when it names a form at all: an unknown id, an id of a
/// non-form element and an empty value all say nothing.
fn named_form(doc: &BaseDocument, node: NodeId) -> Option<NodeId> {
    let owner = attr(doc, node, "form").and_then(|id| doc.get_element_by_id(id))?;
    is_tag(doc, owner, "form").then_some(owner)
}

fn form_owner(doc: &BaseDocument, node: NodeId) -> Option<NodeId> {
    named_form(doc, node)
        .or_else(|| AncestorTraverser::new(doc, node).find(|id| is_tag(doc, *id, "form")))
}

/// The form an Enter in `node` submits: the one the field names with `form=` (through the same
/// owner lookup a click uses), else its nearest `<form>` ancestor. `None` when Enter in `node`
/// submits nothing, i.e. `node` is not a text-like control.
pub fn enter_form(doc: &BaseDocument, node: NodeId) -> Option<NodeId> {
    is_enter_target(doc, node)
        .then(|| form_owner(doc, node))
        .flatten()
}

/// Whether Enter's implicit submission is refused: the form has no submit button and more than one
/// field that blocks the mechanism. A field that blocks it is a text-like `input` — an absent
/// `type` is `text`, which Blitz's own count missed — so a checkbox, radio, button, hidden, file or
/// submit control does not count.
pub fn implicit_submission_blocked(doc: &BaseDocument, form: NodeId) -> bool {
    let mut blocking = 0;
    for id in form_controls(doc, form).0 {
        if is_submit_control(doc, id) {
            return false;
        }
        if blocks_implicit_submission(doc, id) {
            blocking += 1;
        }
    }
    blocking > 1
}

/// Submit the form an Enter in `node` belongs to, with Blitz's own implicit submission prevented:
/// the `form=` target or the nearest ancestor, through the same snapshot and queue a click's submit
/// uses (a `file:` action goes through [`queue_file_form`]). The caller has already refused a
/// blocked implicit submission; this returns whether a navigation was queued.
pub fn queue_enter_submit(
    doc: &BaseDocument,
    node: NodeId,
    policy: Option<&meow_net::ScriptPolicy>,
) -> bool {
    let Some(form) = form_owner(doc, node) else {
        return false;
    };
    queue_file_form(doc, node, true, None) || queue_form_submit(doc, form, None, policy)
}

/// Whether Enter in `node` is the implicit submission: an `input` that is not a button, a checkbox
/// or a radio, the controls whose own activation Enter is.
fn is_enter_target(doc: &BaseDocument, node: NodeId) -> bool {
    is_tag(doc, node, "input")
        && !matches!(
            attr(doc, node, "type"),
            Some("submit" | "button" | "checkbox" | "radio")
        )
}

/// Whether a control is a field that blocks implicit submission: a text-like `input`, the date and
/// time controls included, and an `input` with no `type` (the parser's default is text).
fn blocks_implicit_submission(doc: &BaseDocument, node: NodeId) -> bool {
    is_tag(doc, node, "input")
        && matches!(
            attr(doc, node, "type")
                .map(str::to_ascii_lowercase)
                .as_deref(),
            None | Some(
                "text"
                    | "search"
                    | "email"
                    | "url"
                    | "tel"
                    | "password"
                    | "number"
                    | "date"
                    | "month"
                    | "week"
                    | "time"
                    | "datetime-local"
            )
        )
}

/// Whether a disabled `<fieldset>` disables `node`: any disabled fieldset ancestor does, except for the
/// controls inside that fieldset's first `<legend>` child.
fn in_disabled_fieldset(doc: &BaseDocument, node: NodeId) -> bool {
    let mut below = node;
    for ancestor in AncestorTraverser::new(doc, node) {
        if is_tag(doc, ancestor, "fieldset") && attr(doc, ancestor, "disabled").is_some() {
            let first_legend = doc.get_node(ancestor).and_then(|fieldset| {
                fieldset
                    .children
                    .iter()
                    .copied()
                    .find(|child| is_tag(doc, *child, "legend"))
            });
            if first_legend != Some(below) {
                return true;
            }
        }
        below = ancestor;
    }
    false
}

fn in_form(doc: &BaseDocument, node: NodeId, form: NodeId) -> bool {
    form_owner(doc, node) == Some(form)
}

/// A node's text: what an `<option>` without a `value` sends, and what a `<textarea>` that has no
/// editor yet sends.
fn text_of(doc: &BaseDocument, node: NodeId) -> String {
    doc.get_node(node)
        .map(|node| node.text_content())
        .unwrap_or_default()
}

/// The nodes a submit of `form` carries, in tree order, and the descendants of every `<datalist>` —
/// which are never successful controls (R7). One walk of the form for its own controls and one flat
/// walk of the document for the controls that name the form from outside it and for the datalists.
/// A datalist's descendants are a set, so testing a control against them is one hash lookup: the Vec
/// search R7 measured cost a page 50 000 inputs × 50 000 options comparisons per click. A control that
/// is both inside the form and named from it is added twice and dropped by the dedup, which is cheaper
/// than the ancestor walk per control that used to prevent it (R7).
fn form_controls(doc: &BaseDocument, form: NodeId) -> (Vec<NodeId>, HashSet<NodeId>) {
    let mut controls: Vec<NodeId> = TreeTraverser::new_with_root(doc, form)
        .filter(|id| named_form(doc, *id).is_none_or(|owner| owner == form))
        .collect();
    // Only a form with an `id` can be named from outside it.
    let nameable = attr(doc, form, "id").is_some();
    let mut named: Vec<NodeId> = Vec::new();
    let mut datalists: HashSet<NodeId> = HashSet::new();
    for id in TreeTraverser::new(doc) {
        if is_tag(doc, id, "datalist") {
            datalists.extend(TreeTraverser::new_with_root(doc, id).skip(1));
        } else if nameable && named_form(doc, id) == Some(form) {
            named.push(id);
        }
    }
    if !named.is_empty() {
        controls.extend(named);
        controls.sort_by(|a, b| doc.compare_document_order(*a, *b));
        controls.dedup();
    }
    (controls, datalists)
}

/// The successful controls of one form, in tree order, as name/value entries (D70). Disabled
/// controls, datalist descendants, object elements (listed but not submittable; the entry list skips
/// them, HTML "constructing the entry list"), unchecked checkboxes and radios, unclicked submit
/// controls are left out; a file input contributes its chosen files or an empty file; a select contributes its selected options. This is the
/// browser's form data set, of which Blitz's private `construct_entry_list` implements all but the
/// selects and the submit controls.
fn form_entries(
    doc: &BaseDocument,
    submitter: NodeId,
    click: Option<(f32, f32)>,
) -> Option<FormData> {
    let form = form_owner(doc, submitter)?;
    Some(form_data(doc, form, click, Some(submitter)))
}

/// The data set of `form` for a submit from `submitter`; `None` for a submit with no submitter (a
/// page's `form.submit()`), which sends every successful control and no submit control's name.
fn form_data(
    doc: &BaseDocument,
    form: NodeId,
    click: Option<(f32, f32)>,
    submitter: Option<NodeId>,
) -> FormData {
    let mut entries = FormData::new();
    let mut push = |name: &str, value: EntryValue| {
        entries.0.push(Entry {
            name: name.to_owned(),
            value,
        });
    };

    let (controls, datalists) = form_controls(doc, form);
    for id in controls {
        let Some(el) = doc.get_node(id).and_then(|n| n.element_data()) else {
            continue;
        };
        let tag = &*el.name.local;
        let kind = attr(doc, id, "type")
            .unwrap_or_default()
            .to_ascii_lowercase();
        // A control without a name contributes nothing; check that before the walks below.
        let Some(name) = attr(doc, id, "name").filter(|name| !name.is_empty()) else {
            continue;
        };
        if attr(doc, id, "disabled").is_some()
            || datalists.contains(&id)
            || in_disabled_fieldset(doc, id)
        {
            continue;
        }

        if tag == "select" {
            // blitz-dom tracks no option selectedness (its entry list has this as a TODO), so the
            // `selected` attribute is the only state there is: every marked option for a `multiple`
            // select, the last marked one otherwise, and the first option when none is marked,
            // which is the selectedness a browser's form data set ends up reporting.
            let mut marked: Vec<NodeId> = Vec::new();
            let mut first: Option<NodeId> = None;
            for option in TreeTraverser::new_with_root(doc, id) {
                if !is_tag(doc, option, "option")
                    || attr(doc, option, "disabled").is_some()
                    || !in_form(doc, option, form)
                {
                    continue;
                }
                first.get_or_insert(option);
                if attr(doc, option, "selected").is_some() {
                    marked.push(option);
                }
            }
            let chosen: Vec<NodeId> = if attr(doc, id, "multiple").is_some() {
                marked
            } else {
                marked.pop().or(first).into_iter().collect()
            };
            for option in chosen {
                let value = attr(doc, option, "value")
                    .map(str::to_owned)
                    .unwrap_or_else(|| text_of(doc, option));
                push(name, text(&value));
            }
            continue;
        }

        if tag == "input" {
            match kind.as_str() {
                "checkbox" | "radio" => {
                    if el.checkbox_input_checked() != Some(true) {
                        continue;
                    }
                    push(name, text(attr(doc, id, "value").unwrap_or("on")));
                }
                "image" => {
                    // An image button reports where it was clicked: `name=x.y` plus the integer
                    // fields `name.x` and `name.y` (M5). A keyboard activation has no position, and
                    // an image the click did not reach contributes nothing.
                    if Some(id) == submitter
                        && let Some((x, y)) = click.and_then(|at| image_position(doc, id, at))
                    {
                        push(name, text(&format!("{x}.{y}")));
                        push(&format!("{name}.x"), text(&x.to_string()));
                        push(&format!("{name}.y"), text(&y.to_string()));
                    }
                }
                "submit" => {
                    // Only the submit control that was clicked contributes its name=value, and with
                    // no `value` attribute it carries its label: an `<input type=submit>`'s is
                    // `Submit`, its own default value.
                    if Some(id) == submitter {
                        push(name, text(attr(doc, id, "value").unwrap_or("Submit")));
                    }
                }
                // A reset control and a plain button have no default action that submits, so a click
                // on one sends nothing through this arm.
                "button" | "reset" => {}
                // The files the user chose through the picker, one entry each; with none, the "no
                // selected files" entry: an empty File, which multipart sends as `filename=""` and
                // the other encodings as an empty value. The page never names a file: the choice is
                // kept only while the shown value still names the first chosen file, so a reset or
                // an `input.value = ""` clears it with the value, as a browser's reset does.
                "file" => {
                    let chosen = chosen_files(doc.id(), id);
                    let shown = attr(doc, id, "value").unwrap_or_default();
                    let kept = if chosen
                        .first()
                        .is_some_and(|first| shown == crate::file_picker::fake_path(first))
                    {
                        chosen
                    } else {
                        if !chosen.is_empty() {
                            set_chosen_files(doc.id(), id, Vec::new());
                        }
                        Vec::new()
                    };
                    if kept.is_empty() {
                        push(name, EntryValue::EmptyFile);
                    }
                    for file in kept {
                        push(name, EntryValue::File(file));
                    }
                }
                "hidden" if name.eq_ignore_ascii_case("_charset_") => push(name, text("UTF-8")),
                _ => push(
                    name,
                    EntryValue::String(
                        el.text_input_data()
                            .map(|data| data.editor.text().to_string())
                            .or_else(|| attr(doc, id, "value").map(str::to_owned))
                            .unwrap_or_default(),
                    ),
                ),
            }
            continue;
        }

        if tag == "textarea" {
            let value = el
                .text_input_data()
                .map(|data| data.editor.text().to_string())
                .unwrap_or_else(|| text_of(doc, id));
            push(name, text(&value));
            continue;
        }

        if tag == "button" && Some(id) == submitter && el.is_submit_button() {
            // A button's form value is its `value` attribute or "" (HTML spec; Blink/Gecko), never
            // its text.
            push(name, text(attr(doc, id, "value").unwrap_or_default()));
        }
    }
    entries
}

/// A text entry's value.
fn text(value: &str) -> EntryValue {
    EntryValue::String(value.to_owned())
}

/// A navigation the page asked for: a URL (a link or a GET form), or a form POST with its body
/// already encoded. `main.rs` sends a `post` one through `Navigator::submit` and a GET through
/// `Navigator::form_get_next`, which carries the form's policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavRequest {
    pub url: Url,
    /// `Some((content type, body))` for a POST, `None` for a GET.
    pub post: Option<(String, Vec<u8>)>,
    /// Whether a form submit asked for this GET: `main.rs` routes one through
    /// `Navigator::form_get_next`, so the submitting page's `form-action` is judged on every redirect
    /// hop. A link carries no policy and leaves it false.
    pub form: bool,
    /// Whether this navigation is the user's own, which is what decides whether an attachment may be
    /// saved (S11). A script that asks to navigate marks it, and the mark is taken here, on the
    /// request that mark belongs to (B2); a thread-local taken by the next navigation instead was
    /// how a meta refresh or an Enter-activated link could inherit a script's mark.
    pub download: Download,
    /// Whether the page asked for this navigation as `location.replace`: it takes the current history
    /// entry's place instead of adding one, so a load-time redirect does not leave the page it
    /// replaced behind it. A link, a form and a typed address leave it false.
    pub replace: bool,
    /// Whether a script's `location.hash = …` asked for this navigation: a same-document fragment
    /// move by definition (the setter never loads), so the shell scrolls the page it has whatever
    /// URL the request names — the loaded address with its own fragment, or a path a `pushState`
    /// left in the history. A reload can name the same URL, which is why the mark decides.
    pub fragment: bool,
    /// The id of the document that asked (`NavigationOptions::source_document`), so the shell can drop a
    /// request whose document has since been replaced (F2): a script that queued one just before its page
    /// was swapped out must not act on the page that replaced it.
    pub source: usize,
    /// Whether this navigation opens behind the active tab: a form that carries `target=_blank`, or
    /// the click on a `target=_blank` link that no listener prevented. A script navigation, and a
    /// link whose click did not ask for a tab, leave it false.
    pub new_tab: bool,
}

/// Where a click at `at` (page coordinates, CSS px) landed inside `node`: the click minus the node's
/// absolute position, in whole pixels, as an image button's x and y are sent (M5).
fn image_position(doc: &BaseDocument, node: NodeId, at: (f32, f32)) -> Option<(i32, i32)> {
    let origin = doc.get_node(node)?.absolute_position(0.0, 0.0);
    Some((
        (at.0 - origin.x).round() as i32,
        (at.1 - origin.y).round() as i32,
    ))
}

/// Whether `node` is an `<input type=image>`.
fn is_image_button(doc: &BaseDocument, node: NodeId) -> bool {
    is_tag(doc, node, "input")
        && attr(doc, node, "type").is_some_and(|kind| kind.eq_ignore_ascii_case("image"))
}

/// Submit the form a clicked `<input type=image>` belongs to, through Blitz's own submission code
/// (action, method, enctype). Its click handler knows only `input type=submit` and `<button>`, so
/// without this an image button would submit nothing at all (M5). The entries that are sent are the
/// shell's snapshot, which is where the click's coordinates live.
pub fn submit_image(doc: &BaseDocument, node: NodeId) -> bool {
    let target = clicked_submit_control(doc, node).unwrap_or(node);
    let Some(control) = std::iter::once(target)
        .chain(AncestorTraverser::new(doc, target))
        .find(|id| is_image_button(doc, *id))
    else {
        return false;
    };
    let Some(form) = form_owner(doc, control) else {
        return false;
    };
    doc.submit_form(form, control);
    true
}

/// The default action of a click on a submit control, done where Blitz's own walk would call itself
/// from inside a `<label>`: submit the control's form once, as Blitz's submit arm would. An image
/// button is left to [`submit_image`], which also carries the click's coordinates.
pub(crate) fn submit_click_default(doc: &BaseDocument, node: NodeId) {
    // The same search the submit path uses, started at the clicked node: the first submit control
    // there or above it, hopping to the control a `<label>` is bound to. Starting at the label's
    // bound control instead missed a submit that sits beside a `<input type=button>` in one label.
    let Some(control) = clicked_submit_control(doc, node) else {
        return;
    };
    if is_image_button(doc, control) {
        return;
    }
    if let Some(form) = form_owner(doc, control) {
        doc.submit_form(form, control);
    }
}

/// Blitz calls `navigate_to` from inside event dispatch, so a navigation only queues the request
/// and wakes the event loop; the load happens there. Fragment-only links never get here (Blitz
/// scrolls).
#[derive(Clone)]
pub struct LinkNav {
    queue: Arc<Mutex<Vec<NavRequest>>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl LinkNav {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            queue: Arc::default(),
            wake: Arc::new(wake),
        }
    }

    /// The navigations requested since the last call, oldest first.
    pub fn take(&self) -> Vec<NavRequest> {
        std::mem::take(&mut *self.queue.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Only the most recent request since the last call; earlier ones are dropped.
    pub fn take_last(&self) -> Option<NavRequest> {
        self.take().pop()
    }

    /// The most recent request from `source`, dropping every other request: another document's are
    /// dropped even when they are newer (a script on a page that has since been replaced must not
    /// overwrite a live page's click in the same batch, F2), and the live document's earlier ones are
    /// dropped too. The whole queue is emptied here, so a page that sets `location` in a loop cannot
    /// leave requests behind for later wakes (B1) and the newest one is always the one that loads.
    pub fn take_last_for(&self, source: usize) -> Option<NavRequest> {
        self.take()
            .into_iter()
            .rev()
            .find(|request| request.source == source)
    }

    /// Queue requests that were built elsewhere — the navigations a page's load-time scripts asked
    /// for, held by its document until the window's own queue was installed — and wake the loop once,
    /// as a call from Blitz does. Each already carries its script marks, so S11/B2 and
    /// `location.replace` behave exactly as they do for a post-paint script navigation.
    pub fn requeue(&self, requests: Vec<NavRequest>) {
        if requests.is_empty() {
            return;
        }
        let mut queue = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        for request in requests {
            queue.retain(|queued| queued.source != request.source);
            queue.push(request);
        }
        drop(queue);
        (self.wake)();
    }
}

/// Longest URL that may become a navigation request: [`MAX_URL_BYTES`], documented where the cap is
/// enforced. Over the cap the request is dropped here, before it is queued, and the funnel in
/// `Navigator::go_from_next` refuses one that arrives by another route (a `refresh` or a new-tab open).
impl NavigationProvider for LinkNav {
    fn navigate_to(&self, options: NavigationOptions) {
        // S11/B2: the page's script marks the navigation it asks for, and this is where that request
        // becomes a `NavRequest` — so the mark is bound to its own request and cannot be inherited by
        // the next navigation (a meta refresh, an Enter-activated link).
        let scripted = meow_js::take_script_navigation();
        let download = if scripted {
            Download::Refuse
        } else {
            Download::Allow
        };
        // The same request's other marks: a `location.replace` takes the current entry's place, and a
        // `location.hash = …` is a same-document fragment move that never loads.
        let replace = meow_js::take_script_replace();
        let fragment = meow_js::take_script_fragment();
        // A `window.open` the user's press allowed: the page's own request for a background tab.
        let script_new_tab = meow_js::take_script_new_tab();
        // Blitz's GET query and POST entry list miss selects and submit inputs (D70). The form
        // snapshot from the click replaces both; a navigation from a script has none, so its
        // entries from Blitz stand. Always take it: a link must not inherit an earlier form.
        let entries = take_form_snapshot();
        // A form is the only navigation that brings a content type (D70); a link inside a form must
        // not inherit its target, so only a form submit uses the form's mark. The blank-click mark is
        // the click being dispatched: the navigation that click's own default action queues is the
        // tab, whatever URL the element holds by then, while a listener's script navigation carries
        // the script mark above and does not take it. Take the form mark first either way: the
        // URL-cap check below must not leave it for the next navigation.
        let form = options.content_type.is_some();
        let form_new_tab = take_form_new_tab() && form && !scripted;
        let new_tab = form_new_tab
            || (scripted && script_new_tab)
            || (options.content_type.is_none() && !scripted && blank_click_is_active());
        // F4: over the cap the request is dropped here, before it is queued or the loop is woken — after the
        // two marks are taken, so neither leaks into the next navigation.
        if options.url.as_str().len() > MAX_URL_BYTES {
            eprintln!("meow-shell: ignoring a navigation to a URL over {MAX_URL_BYTES} bytes");
            return;
        }
        let request = if options.method == Method::GET {
            let mut url = options.url.clone();
            // Only a form submit brings entries here: blitz-dom passes the form's `enctype` for one
            // and nothing for a link or a script navigation. Replacing the query Blitz built from
            // its own entry list is also what drops the action's own query, as a browser does.
            if let Some(entries) = entries.filter(|_| options.content_type.is_some()) {
                url.set_query(None);
                url.query_pairs_mut().extend_pairs(pairs(&entries));
            }
            NavRequest {
                url,
                post: None,
                form,
                download,
                replace,
                fragment,
                source: options.source_document,
                new_tab,
            }
        } else if options.method == Method::POST {
            // A POST form arrives as the entry list, which this encodes into the body the form's
            // `enctype` names (the snapshot when there is one, Blitz's list otherwise).
            let content_type = options.content_type.as_deref().unwrap_or(URLENCODED);
            let (content_type, body) = match &entries {
                Some(entries) => encode_form(content_type, entries),
                None => form_body(&options),
            };
            NavRequest {
                url: options.url,
                post: Some((content_type, body)),
                form,
                download,
                replace,
                // A POST never comes from the hash setter, which navigates with `navigateFragment`.
                fragment: false,
                source: options.source_document,
                new_tab,
            }
        } else {
            // No form sends another method: a form's `put`, `delete` or unknown method arrives here
            // as GET (Forms send an unknown method as GET), so this is a navigation nothing builds.
            eprintln!("meow-shell: ignoring {} {}", options.method, options.url);
            return;
        };
        let mut queue = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        // Only the newest request per document is ever used (`take_last_for`), so a script that sets
        // `location` in a loop must not queue every URL it names until the next wake (B1): the newest
        // from this document replaces the last one in place.
        queue.retain(|queued| queued.source != request.source);
        queue.push(request);
        drop(queue);
        (self.wake)();
    }
}

/// The body of a form POST: `(content type, body)` for whatever the submit carried.
fn form_body(options: &NavigationOptions) -> (String, Vec<u8>) {
    let content_type = options.content_type.as_deref().unwrap_or(URLENCODED);
    match &options.document_resource {
        Body::Form(entries) => encode_form(content_type, entries),
        Body::Bytes(bytes) => (content_type.to_owned(), bytes.to_vec()),
        Body::Empty => (content_type.to_owned(), Vec::new()),
    }
}

/// The HTML standard's newline normalisation for a submitted entry: a lone CR or LF becomes CRLF.
fn crlf(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n")
}

/// Encodes a form's entries as the request body. `content_type` is the form's `enctype`:
/// `multipart/form-data` gets one part per entry, `text/plain` one `name=value` line per entry, and
/// anything else is urlencoded (the HTML default). A file entry is a part with a `filename` and the
/// file's bytes in multipart, and its file name alone in the other two encodings (HTML "converting an
/// entry list to a name-value pairs list"); a file input with nothing chosen sends `filename=""` and an
/// empty `application/octet-stream` body, as a browser does. A file's bytes are read up to what the
/// form's `MAX_CHOSEN_BYTES` has left: one that has grown past it, or cannot be read now, sends its
/// name with an empty body.
pub fn encode_form(content_type: &str, entries: &FormData) -> (String, Vec<u8>) {
    let enctype = content_type.trim().to_ascii_lowercase();
    if enctype.starts_with(MULTIPART) {
        let boundary = boundary();
        let mut body = Vec::new();
        // The files of every file input share one cap, as the picker bounds the chosen files
        // together: a body bounded per file alone could reach `MAX_CHOSEN_FILES` times the cap.
        let mut left = crate::file_picker::MAX_CHOSEN_BYTES;
        for entry in entries.0.iter() {
            let name = part_name(&entry.name);
            match &entry.value {
                EntryValue::String(value) => body.extend_from_slice(
                    format!(
                        "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{}\r\n",
                        crlf(value)
                    )
                    .as_bytes(),
                ),
                EntryValue::EmptyFile => file_part(
                    &mut body,
                    &boundary,
                    &name,
                    "",
                    "application/octet-stream",
                    &[],
                ),
                EntryValue::File(path) => {
                    // A file that cannot be read now (moved, unreadable) or has grown past what the
                    // form may still send since the pick still sends its name with an empty body
                    // rather than dropping the field the server expects.
                    let bytes = crate::file_picker::chosen_bytes(path, left).unwrap_or_default();
                    left = left.saturating_sub(bytes.len() as u64);
                    let media = crate::file_picker::media_type_for(path);
                    file_part(&mut body, &boundary, &name, &file_name(path), media, &bytes);
                }
            }
        }
        body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
        (format!("{MULTIPART}; boundary={boundary}"), body)
    } else if enctype == TEXT_PLAIN {
        // The HTML standard's `text/plain` encoding: the name, `=`, the value, then CRLF, with no
        // percent-encoding — a plain-text endpoint reads the pairs as the page wrote them.
        let mut body = String::new();
        for (name, value) in pairs(entries) {
            body.push_str(&crlf(name));
            body.push('=');
            body.push_str(&crlf(&value));
            body.push_str("\r\n");
        }
        (TEXT_PLAIN.to_owned(), body.into_bytes())
    } else {
        let mut body = String::new();
        url::form_urlencoded::Serializer::new(&mut body)
            .extend_pairs(pairs(entries).map(|(name, value)| (crlf(name), crlf(&value))));
        (URLENCODED.to_owned(), body.into_bytes())
    }
}

/// A form's entries as name/value pairs, for the urlencoded, `text/plain` and GET encodings: a file
/// entry's value is the file's name, empty when nothing was chosen.
fn pairs(entries: &FormData) -> impl Iterator<Item = (&str, String)> {
    entries.0.iter().map(|entry| {
        let value = match &entry.value {
            EntryValue::String(value) => value.clone(),
            EntryValue::EmptyFile => String::new(),
            EntryValue::File(path) => file_name(path),
        };
        (entry.name.as_str(), value)
    })
}

/// The name a file is sent under: the last path component, never the directory it came from.
fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// One multipart file part, sent as `media`: the chosen file's type from its extension, or
/// `application/octet-stream`, the default the HTML standard gives an empty File and what a server
/// reads as "bytes, look at them yourself".
fn file_part(
    body: &mut Vec<u8>,
    boundary: &str,
    name: &str,
    filename: &str,
    media: &str,
    bytes: &[u8],
) {
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{}\"\r\n\
             Content-Type: {media}\r\n\r\n",
            part_name(filename)
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(b"\r\n");
}

/// A multipart part's name cannot carry a quote or a line break; percent-escape them rather than
/// let a page-controlled name break the framing.
fn part_name(name: &str) -> String {
    name.replace('%', "%25")
        .replace('"', "%22")
        .replace(['\r', '\n'], " ")
}

/// A boundary for one request. Any value that does not appear in the entries is valid, so the
/// clock and the pid are enough to keep two submits in one run apart.
fn boundary() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("----meow{nanos:x}{:x}", std::process::id())
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Scroll {
    /// Lines (arrows): down is positive.
    Lines(i8),
    /// Viewports (PageUp/PageDown/Space): down is positive.
    Pages(i8),
    Top,
    Bottom,
}

pub fn scroll_for_key(key: KeyCode, shift: bool) -> Option<Scroll> {
    Some(match key {
        KeyCode::ArrowDown => Scroll::Lines(1),
        KeyCode::ArrowUp => Scroll::Lines(-1),
        KeyCode::PageDown => Scroll::Pages(1),
        KeyCode::PageUp => Scroll::Pages(-1),
        KeyCode::Space => Scroll::Pages(if shift { -1 } else { 1 }),
        KeyCode::Home => Scroll::Top,
        KeyCode::End => Scroll::Bottom,
        _ => return None,
    })
}

/// True when a key belongs to the page: a text field has focus (M5 will have them; an anchor or
/// the body focus does not count, or a clicked link would stop the arrows scrolling).
pub fn page_wants_keys(doc: &BaseDocument) -> bool {
    doc.get_focussed_node_id()
        .and_then(|id| doc.get_node(id))
        .and_then(|n| n.element_data())
        .is_some_and(|e| e.text_input_data().is_some())
}

/// Select every piece of the page's text (Ctrl+A), from the start of its first inline root to the end of
/// its last one — which is what `get_selected_text` then reads back, and what Ctrl+C copies. False when
/// there is nothing selected to select: nothing is laid out yet, or the page has no text.
///
/// A focused text field is not this: it selects its own text, so the caller hands the key to the page
/// ([`page_wants_keys`]) instead of calling this.
pub fn select_all_text(doc: &mut BaseDocument) -> bool {
    let roots: Vec<(NodeId, usize)> = TreeTraverser::new(doc)
        .filter_map(|id| inline_text_len(doc, id).map(|len| (id, len)))
        .collect();
    let Some(&(first, _)) = roots.first() else {
        return false;
    };
    let (last, end) = roots[roots.len() - 1];
    doc.set_text_selection(first, 0, last, end);
    true
}

/// The length of an inline root's layout text, which is what a selection offset counts bytes into;
/// `None` for any other node, and for a root whose text is empty (nothing to select there).
fn inline_text_len(doc: &BaseDocument, id: NodeId) -> Option<usize> {
    let layout = doc
        .get_node(id)?
        .element_data()?
        .inline_layout_data
        .as_ref()?;
    (!layout.text.is_empty()).then_some(layout.text.len())
}

/// Scroll the viewport; Blitz clamps to the document. `viewport_h` is in CSS px.
pub fn apply_scroll(doc: &mut BaseDocument, scroll: Scroll, viewport_h: f64) {
    let y = doc.viewport_scroll().y;
    let target = match scroll {
        Scroll::Lines(n) => y + f64::from(n) * LINE_PX,
        Scroll::Pages(n) => y + f64::from(n) * viewport_h * 0.9,
        Scroll::Top => 0.0,
        Scroll::Bottom => f64::MAX,
    };
    // `scroll_viewport_by` clamps (so the huge Bottom delta stops at the end) and its y is inverted.
    doc.scroll_viewport_by(0.0, -(target - y).clamp(-1e9, 1e9));
}

/// Scroll the viewport so its top sits at `offset` (CSS px); Blitz clamps it to the document, so a
/// history restore larger than the page now is stops at the page's end. The sideways offset is kept
/// where it stands.
pub fn scroll_to(doc: &mut BaseDocument, offset: f64) {
    let x = doc.viewport_scroll().x;
    scroll_to_xy(doc, x, offset);
}

/// Scroll the viewport so its top-left corner sits at `(x, y)` (CSS px), each axis held the way
/// [`scroll_to`] holds y: Blitz's own clamp is what stops a move past the document's end.
pub fn scroll_to_xy(doc: &mut BaseDocument, x: f64, y: f64) {
    let here = doc.viewport_scroll();
    let bound = meow_js::MAX_SCROLL_OFFSET;
    let wanted_x = x.clamp(0.0, bound);
    let wanted_y = y.clamp(0.0, bound);
    // `scroll_viewport_by`'s offsets are inverted, as `apply_scroll` writes them.
    doc.scroll_viewport_by(
        -(wanted_x - here.x).clamp(-bound, bound),
        -(wanted_y - here.y).clamp(-bound, bound),
    );
}

/// Whether `url` is a same-document fragment navigation, and if so scrolls the document on screen to
/// that fragment — or to the top for an empty one — and returns `true`. `marked` is a script's
/// `location.hash = …`: a fragment move by definition (the HTML setter never loads), so it scrolls
/// whatever URL it names — the loaded address with the fragment it already has, or a path a
/// `pushState` left in the history. An unmarked request keeps the URL rule: the same address with a
/// different fragment is the move a clicked `#link` makes (Blitz scrolls it itself), and the same
/// address with the same fragment is a reload, which the caller loads.
pub fn scroll_to_fragment(doc: &mut BaseDocument, url: &Url, marked: bool) -> bool {
    if !marked {
        let mut wanted = url.clone();
        let mut current = doc.url().clone();
        if wanted.fragment() == current.fragment() {
            return false;
        }
        wanted.set_fragment(None);
        current.set_fragment(None);
        if wanted != current {
            return false;
        }
    }
    doc.scroll_to_fragment(url.fragment().unwrap_or_default());
    true
}

/// The `<a href>` that is `node` or its nearest such ancestor.
fn anchor_at(doc: &BaseDocument, node: NodeId) -> Option<NodeId> {
    let mut id = Some(node);
    while let Some(n) = id.and_then(|i| doc.get_node(i)) {
        if is_tag(doc, n.id, "a") && attr(doc, n.id, "href").is_some() {
            return Some(n.id);
        }
        id = n.parent;
    }
    None
}

/// The link under `node` (the node itself or an ancestor `<a href>`), resolved against the page.
pub fn link_at(doc: &BaseDocument, node: NodeId) -> Option<Url> {
    let a = anchor_at(doc, node)?;
    doc.url().join(attr(doc, a, "href")?).ok()
}

/// The link under `node` when its anchor says `target=_blank`: Blitz ignores `target`, so the shell
/// opens it in a background tab, the Ctrl-click path. There is no `window.opener` to cut, so it is
/// `noopener` by construction.
pub fn new_tab_link_at(doc: &BaseDocument, node: NodeId) -> Option<Url> {
    let a = anchor_at(doc, node)?;
    let target = attr(doc, a, "target")?;
    if target.trim().eq_ignore_ascii_case("_blank") {
        link_at(doc, a)
    } else {
        None
    }
}

/// The link the pointer is over.
pub fn hovered_link(doc: &BaseDocument) -> Option<Url> {
    link_at(doc, doc.get_hover_node_id()?)
}

/// The `target=_blank` link the pointer is over.
pub fn hovered_new_tab_link(doc: &BaseDocument) -> Option<Url> {
    new_tab_link_at(doc, doc.get_hover_node_id()?)
}

/// The elements Tab walks, in document order. Blitz decides what accepts focus
/// (`ElementData::is_focussable`: `<a>`/`<area>` with an `href`, `<button>`, `<input>`, `<select>`,
/// `<textarea>`, `<summary>`, and anything with a non-negative `tabindex` — but nothing disabled).
/// Blitz reads `disabled` through `attr_parsed`, which the bare attribute the parser writes for
/// `<input disabled>` does not satisfy, so a node carrying the attribute — any value — is filtered
/// out here before `is_focussable` is asked. Both directions walk this one list, so Tab and Shift+Tab
/// skip it alike.
pub fn focusables(doc: &BaseDocument) -> Vec<NodeId> {
    TreeTraverser::new(doc)
        .filter(|id| {
            attr(doc, *id, "disabled").is_none()
                && doc.get_node(*id).is_some_and(|node| node.is_focussable())
        })
        .collect()
}

/// Tab (`back` = false) or Shift+Tab: move the focus to the next, or previous, focusable element in
/// document order, which is what makes `:focus` (and `:focus-within`) style the element Blitz holds.
/// With nothing focused yet Tab starts at the first element and Shift+Tab at the last. `None` means
/// the walk ran past either end: focus stays where it was, as a browser hands it back to its own UI.
/// (Blitz's own `focus_next_node`/`focus_prev_node` wrap around the document instead, so this walks
/// the list itself and moves the focus with `set_focus_to`, which is the same state change plus the
/// focus/blur events.)
pub fn focus_step(doc: &mut BaseDocument, back: bool) -> Option<NodeId> {
    let all = focusables(doc);
    // Blitz reports the root element as "the focused node" while nothing is focused, so a current
    // focus that is not in this list means "start at the end Tab starts at".
    let current = doc
        .get_focussed_node_id()
        .and_then(|id| all.iter().position(|candidate| *candidate == id));
    let target = match current {
        None if back => *all.last()?,
        None => *all.first()?,
        Some(at) if back => *all.get(at.checked_sub(1)?)?,
        Some(at) => *all.get(at + 1)?,
    };
    doc.set_focus_to(target).then_some(target)
}

/// What Enter, or Space, on the focused element asks the shell to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Activation {
    /// Follow this link. The shell owns the `Navigator`, so it loads it with `Navigator::go`.
    Link(Url),
    /// Open this `target=_blank` link in a background tab, as a Ctrl-click would.
    NewTab(Url),
    /// A button was clicked here. Whatever it does (a form submit) travels the usual `LinkNav`
    /// queue, the same path a mouse click takes.
    Clicked,
    /// Nothing to activate: Space falls through to scrolling and Enter does nothing.
    None,
}

/// Enter (`space` = false) or Space on the focused element: a focused link is followed (Enter only —
/// Space scrolls a page, in this browser as in others), a focused button is clicked. The click is
/// the pointer sequence a mouse click sends, so Blitz's own activation is what runs: a form submit
/// reaches the navigation provider, exactly as it does for the pointer.
///
/// The caller hands this the plain document, so the click below does not pass through
/// `PageDoc::handle_ui_event`, which is what takes the form snapshot for a real click (D70). The
/// focused button is the submitter, so the snapshot is taken here instead.
pub fn activate(doc: &mut BaseDocument, space: bool) -> Activation {
    match plan_activation(doc, space) {
        Planned::Link(url, _) => Activation::Link(url),
        // A plain document has no page listeners to run, so the caller opens the tab itself; a
        // `PageDoc` sends the click instead and the tab comes from the navigation it queues.
        Planned::NewTab(url, _) => Activation::NewTab(url),
        Planned::Click(id, event) => {
            snapshot_form(doc, id, Some((event.coords.page_x, event.coords.page_y)));
            doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
            doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
            // Blitz's click handler has no `<input type=image>` branch; the shell submits it.
            submit_image(doc, id);
            Activation::Clicked
        }
        Planned::Nothing => Activation::None,
    }
}

/// What Enter or Space on the focused element would do, decided but not done, so the caller can do it
/// through whatever receives UI events for that document (P2-7: a page's own listeners).
pub enum Planned {
    /// A focused link, with the click that follows it.
    Link(Url, BlitzPointerEvent),
    /// A focused `target=_blank` link, with the click that follows it: the page's listeners run on
    /// that click, and only a click none of them prevented opens the link in a background tab, the
    /// Ctrl-click way.
    NewTab(Url, BlitzPointerEvent),
    /// A focused button, and the click that presses it.
    Click(NodeId, BlitzPointerEvent),
    Nothing,
}

/// The decision [`activate`] makes, without sending anything.
pub fn plan_activation(doc: &BaseDocument, space: bool) -> Planned {
    let Some(id) = doc.get_focussed_node_id() else {
        return Planned::Nothing;
    };
    let click = || {
        doc.get_node(id)
            .map(|node| node.synthetic_click_event_data(Default::default()))
    };
    if !space && let Some(url) = new_tab_link_at(doc, id) {
        return match click() {
            Some(event) => Planned::NewTab(url, event),
            None => Planned::Nothing,
        };
    }
    if !space && let Some(url) = link_at(doc, id) {
        return match click() {
            Some(event) => Planned::Link(url, event),
            None => Planned::Nothing,
        };
    }
    // Space toggles a checkbox or radio; Enter toggles a checkbox too. A radio answers Space only.
    if !is_button(doc, id) && !toggles(doc, id, space) {
        return Planned::Nothing;
    }
    match click() {
        Some(event) => Planned::Click(id, event),
        None => Planned::Nothing,
    }
}

/// A `<button>`, or an `<input>` that acts as one (`submit`, `button`, `reset`, `image`): the
/// elements Space and Enter activate.
fn is_button(doc: &BaseDocument, id: NodeId) -> bool {
    is_tag(doc, id, "button")
        || input_type(doc, id)
            .is_some_and(|kind| matches!(kind.as_str(), "submit" | "button" | "reset" | "image"))
}

/// Whether Space or Enter on `id` toggles it: Space on a checkbox or radio, Enter on a checkbox. A
/// radio answers Space only, as in other browsers.
pub(crate) fn toggles(doc: &BaseDocument, id: NodeId, space: bool) -> bool {
    match input_type(doc, id).as_deref() {
        Some("checkbox") => true,
        Some("radio") => space,
        _ => false,
    }
}

/// The lowercased `type` of an `<input>`; `None` for any other element or an input without one.
fn input_type(doc: &BaseDocument, id: NodeId) -> Option<String> {
    if !is_tag(doc, id, "input") {
        return None;
    }
    attr(doc, id, "type").map(str::to_ascii_lowercase)
}
