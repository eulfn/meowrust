//! Form controls (D70), window-free: every successful control must reach the request, GET or POST.
//!
//! The page is a `PageDoc`, the document the window shows and the one that takes the form snapshot.
//! The clicks and keys are Blitz's own event path, so this also pins what Blitz does by itself: it
//! toggles a checkbox or a radio on a click, and its entry list carries neither a `<select>` nor a
//! submit control.

use std::sync::Arc;

use blitz_dom::{BaseDocument, Document, DocumentConfig, NodeId};
use blitz_html::HtmlDocument;
use blitz_traits::events::{BlitzKeyEvent, KeyState, UiEvent, UiEventData};
use blitz_traits::shell::{ColorScheme, Viewport};
use keyboard_types::Modifiers;
use meow_shell::interact::{LinkNav, NavRequest};
use meow_shell::page::PageDoc;

/// One form with every control a submission must carry, and four that must not be sent: an
/// unchecked checkbox, a disabled (checked) one, a checked radio of another group, and a selected
/// but disabled option. The last select has no `selected` at all: a browser sends the last marked
/// option of a single select, and the first option when none is marked.
const FORM: &str = "<!doctype html><title>Form</title><body>\
    <form action=\"http://example.test/submit\" method=\"post\">\
    <input type=\"hidden\" id=\"hid\" name=\"hid\" value=\"h\">\
    <input type=\"text\" id=\"user\" name=\"user\" value=\"alice\">\
    <input type=\"checkbox\" id=\"cc\" name=\"cc\" value=\"yes\" checked>\
    <input type=\"checkbox\" id=\"off\" name=\"off\">\
    <input type=\"checkbox\" id=\"no\" name=\"no\" value=\"x\" checked disabled>\
    <input type=\"radio\" id=\"free\" name=\"plan\" value=\"free\">\
    <input type=\"radio\" id=\"pro\" name=\"plan\" value=\"pro\" checked>\
    <select id=\"color\" name=\"color\" multiple>\
    <option value=\"r\" selected>Red</option>\
    <option value=\"g\">Green</option>\
    <option value=\"b\" selected>Blue</option>\
    <option value=\"d\" selected disabled>Disabled</option>\
    </select>\
    <select id=\"size\" name=\"size\"><option value=\"s\" selected>Small</option></select>\
    <select id=\"mode\" name=\"mode\"><option>Fast</option><option>Slow</option></select>\
    <textarea id=\"note\" name=\"note\">hello world</textarea>\
    <button type=\"submit\" id=\"go\" name=\"go\" value=\"save\">Save</button>\
    <input type=\"submit\" id=\"alt\" name=\"alt\" value=\"other\">\
    </form></body>";

/// The body a submit of `FORM` must have, in tree order: each select's options in place, the
/// clicked `<button>` at the end, and none of the unchecked, disabled or unclicked controls.
const BODY: &str = "hid=h&user=alice&cc=yes&plan=pro&color=r&color=b&size=s&mode=Fast\
                    &note=hello+world&go=save";

fn build(html: &str) -> (PageDoc, LinkNav) {
    let html = HtmlDocument::from_html(
        html,
        DocumentConfig {
            viewport: Some(Viewport::new(800, 600, 1.0, ColorScheme::Light)),
            ..DocumentConfig::default()
        },
    );
    let mut doc = PageDoc::new(html, None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    // Pointer clicks hit-test the laid-out boxes, and a checkbox only learns its `checked`
    // attribute when its box is built.
    doc.resolve_at_frame_time();
    (doc, links)
}

fn page() -> (PageDoc, LinkNav) {
    build(FORM)
}

fn node(doc: &BaseDocument, selector: &str) -> NodeId {
    doc.query_selector(selector)
        .expect("selector")
        .unwrap_or_else(|| panic!("no {selector}"))
}

/// The full pointer sequence Blitz uses for a click; the form submit happens on this path.
fn click(doc: &mut PageDoc, selector: &str) {
    let node = node(doc, selector);
    let event = doc
        .get_node(node)
        .expect("node")
        .synthetic_click_event_data(Default::default());
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
}

/// A click on an `<input>` whose Blitz default action walks past it into its own `<label>` — a submit
/// here, in a label without `for` — must not loop: the walk climbs to the label, whose bound input is
/// the very control it started from, and the pinned Blitz 0.3.0-beta.7 has no guard for that.
#[test]
fn a_click_on_a_submit_input_inside_its_label_does_not_crash() {
    let (mut doc, links) = build(
        "<!doctype html><title>Label</title><body>\
         <form action=\"http://example.test/f\" method=\"post\">\
         <label><input type=\"submit\" name=\"go\" value=\"g\"></label></form></body>",
    );
    click(&mut doc, "[type=submit]");
    let request = links.take_last().expect("the form still submitted");
    assert_eq!(request.url.as_str(), "http://example.test/f");
}

/// The same walk on a label's text: a `<label for>` whose control is a submit input, clicked on the
/// label itself, would also loop through the control's own submit and back into the label.
#[test]
fn a_click_on_a_label_whose_submit_is_bound_to_it_does_not_crash() {
    let (mut doc, links) = build(
        "<!doctype html><title>Label</title><body>\
         <form action=\"http://example.test/f\" method=\"post\">\
         <label id=\"lab\" for=\"go\">Send <input id=\"go\" type=\"submit\" name=\"go\" value=\"g\">\
         </label></form></body>",
    );
    click(&mut doc, "#lab");
    let request = links.take_last().expect("the form still submitted");
    assert_eq!(request.url.as_str(), "http://example.test/f");
}

/// A `<input type=button>` inside a label has no default action, so the walk must end quietly: no
/// submit, no recursion.
#[test]
fn a_click_on_a_button_input_inside_its_label_does_not_crash() {
    let (mut doc, links) = build(
        "<!doctype html><title>Label</title><body>\
         <form action=\"http://example.test/f\" method=\"post\">\
         <label><input type=\"button\" name=\"b\" value=\"x\"></label></form></body>",
    );
    click(&mut doc, "[type=button]");
    assert!(
        links.take_last().is_none(),
        "a plain button submitted a form"
    );
}

/// The same shape on a scripted page: the page's click listener runs, and the submit the click makes
/// is the shell's now, not Blitz's looping default action.
#[test]
fn a_click_on_a_submit_input_inside_its_label_does_not_crash_on_a_scripted_page() {
    let (mut doc, links) = scripted(
        "<!doctype html><title>Label</title><body>\
         <form action=\"http://example.test/out\" method=\"post\">\
         <label><input type=\"submit\" name=\"go\" value=\"g\"></label>\
         <input type=\"hidden\" name=\"hid\" value=\"h\"></form><p id=\"seen\"></p><script>\
         document.querySelector('[type=submit]').addEventListener('click', function () {\
           document.getElementById('seen').textContent = 'clicked'; });\
         </script></body>",
    );
    click(&mut doc, "[type=submit]");
    assert_eq!(text_of(&doc, "#seen"), "clicked");
    let request = links.take_last().expect("the form submitted");
    assert_eq!(request.url.as_str(), "http://example.test/out");
}

/// Enter, pressed and released, on whatever has focus.
fn press_enter(doc: &mut PageDoc) {
    let event = |state| BlitzKeyEvent {
        key: "Enter".parse().unwrap(),
        code: "Enter".parse().unwrap(),
        modifiers: Default::default(),
        location: Default::default(),
        is_auto_repeating: false,
        is_composing: false,
        state,
        text: None,
    };
    doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyDown(event(
        KeyState::Pressed,
    ))));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyUp(event(
        KeyState::Released,
    ))));
}

fn checked(doc: &BaseDocument, selector: &str) -> bool {
    doc.get_node(node(doc, selector))
        .and_then(|n| n.element_data())
        .and_then(|el| el.checkbox_input_checked())
        .unwrap_or(false)
}

fn post_body(request: &NavRequest) -> String {
    let (content_type, body) = request.post.clone().expect("a POST carries a body");
    assert_eq!(content_type, "application/x-www-form-urlencoded");
    String::from_utf8(body).expect("utf8 body")
}

/// Blitz toggles checkboxes and radio groups on a pointer click already: the shell must not do it a
/// second time, or a checked control would be sent unchecked.
#[test]
fn blitz_toggles_checkboxes_and_radios() {
    let (mut doc, links) = page();
    assert!(
        checked(&doc, "#cc"),
        "the fixture's checkbox starts checked"
    );
    assert!(!checked(&doc, "#off"));
    assert!(checked(&doc, "#pro"));

    click(&mut doc, "#cc");
    assert!(!checked(&doc, "#cc"), "a checked checkbox unchecks");
    click(&mut doc, "#off");
    assert!(checked(&doc, "#off"), "an unchecked checkbox checks");
    click(&mut doc, "#free");
    assert!(checked(&doc, "#free"), "a radio checks");
    assert!(!checked(&doc, "#pro"), "and unchecks its group");
    assert!(
        links.take_last().is_none(),
        "none of those clicks submits a form"
    );
}

/// A POST carries every successful control, in tree order, including the options of a multiple
/// select and the clicked submit button — neither of which Blitz's own entry list has.
#[test]
fn a_post_carries_every_successful_control() {
    let (mut doc, links) = page();
    click(&mut doc, "#go");
    let request = links.take_last().expect("the form submitted");
    assert_eq!(request.url.as_str(), "http://example.test/submit");
    assert_eq!(post_body(&request), BODY);
}

/// A GET builds the same pairs into the query string, replacing the query the action carried.
#[test]
fn a_get_carries_every_successful_control() {
    let get = FORM.replace("method=\"post\"", "method=\"get\"").replace(
        "action=\"http://example.test/submit\"",
        "action=\"http://example.test/go?a=1\"",
    );
    let (mut doc, links) = build(&get);
    click(&mut doc, "#go");
    let request = links.take_last().expect("the form submitted");
    assert!(request.post.is_none(), "a GET has no body");
    assert_eq!(
        request.url.as_str(),
        format!("http://example.test/go?{BODY}")
    );
}

/// The submit control that was clicked is the one whose name=value is sent.
#[test]
fn the_clicked_submit_control_is_the_one_sent() {
    let (mut doc, links) = page();
    click(&mut doc, "#alt");
    let request = links.take_last().expect("the form submitted");
    assert_eq!(
        post_body(&request),
        "hid=h&user=alice&cc=yes&plan=pro&color=r&color=b&size=s&mode=Fast\
         &note=hello+world&alt=other"
    );
}

/// A `<button>`'s form value is its `value` attribute or the empty string, never its text (HTML
/// spec; Blink and Gecko both send `go=` for `<button name=go>Save</button>`). Only an
/// `<input type=submit>` falls back to its default `Submit` when it has no `value`. A reset or a
/// plain button input contributes nothing of its own.
#[test]
fn a_button_without_a_value_sends_empty_and_a_submit_input_sends_submit() {
    let (mut doc, links) = build(
        "<!doctype html><title>Label</title><body>\
         <form action=\"http://example.test/button\" method=\"post\">\
         <button name=\"go\">Save</button></form></body>",
    );
    click(&mut doc, "button");
    let request = links.take_last().expect("the form submitted");
    assert_eq!(post_body(&request), "go=");

    let (mut doc, links) = build(
        "<!doctype html><title>Label</title><body>\
         <form action=\"http://example.test/input\" method=\"post\">\
         <input type=\"reset\" name=\"r\" value=\"reset\">\
         <input type=\"button\" name=\"b\" value=\"b\">\
         <input type=\"submit\" name=\"go\"></form></body>",
    );
    click(&mut doc, "[type=submit]");
    let request = links.take_last().expect("the form submitted");
    assert_eq!(post_body(&request), "go=Submit");
}

/// The `value` attribute still wins over the label, for both kinds of submit control.
#[test]
fn an_explicit_value_wins_over_the_label() {
    let (mut doc, links) = build(
        "<!doctype html><title>Value</title><body>\
         <form action=\"http://example.test/v\" method=\"post\">\
         <button name=\"go\" value=\"save\">Save</button>\
         <input type=\"submit\" name=\"alt\" value=\"other\"></form></body>",
    );
    click(&mut doc, "button");
    assert_eq!(
        post_body(&links.take_last().expect("the button submitted")),
        "go=save"
    );
    click(&mut doc, "[type=submit]");
    assert_eq!(
        post_body(&links.take_last().expect("the input submitted")),
        "alt=other"
    );
}

/// The `value` is page text, so a page cannot smuggle a second pair through it: the value is
/// encoded like any other, and `&` and `=` inside it stay inside the one value.
#[test]
fn a_submit_value_cannot_inject_another_pair() {
    let (mut doc, links) = build(
        "<!doctype html><title>Inject</title><body>\
         <form action=\"http://example.test/i\" method=\"post\">\
         <button name=\"go\" value=\"a&amp;b=c\">x</button></form></body>",
    );
    click(&mut doc, "button");
    let request = links.take_last().expect("the form submitted");
    assert_eq!(post_body(&request), "go=a%26b%3Dc");
}

/// M5: an `<input type=image>` reports where it was clicked. The test's synthetic click lands at the
/// centre of the image's laid-out box, so the submit must carry that centre — `name=x.y` with the
/// integer `name.x` and `name.y` — and the other image input, never clicked, must add no field.
#[test]
fn a_clicked_image_button_sends_its_coordinates() {
    let (mut doc, links) = build(
        "<!doctype html><title>Image</title><body>\
         <form action=\"http://example.test/one\" method=\"post\">\
         <input type=\"text\" name=\"q\" value=\"x\">\
         <input type=\"image\" id=\"go\" name=\"go\" style=\"width:100px;height:40px\" alt=\"go\">\
         <input type=\"image\" id=\"off\" name=\"off\" style=\"width:100px;height:40px\" alt=\"off\">\
         </form></body>",
    );
    let size = doc
        .get_node(node(&doc, "#go"))
        .expect("the image button")
        .final_layout()
        .size;
    let (x, y) = (
        (size.width / 2.0).round() as i32,
        (size.height / 2.0).round() as i32,
    );
    click(&mut doc, "#go");
    let request = links.take_last().expect("the form submitted");
    assert_eq!(
        post_body(&request),
        format!("q=x&go={x}.{y}&go.x={x}&go.y={y}")
    );
}

/// Enter in a text field submits the form the field belongs to, with every control.
#[test]
fn enter_in_a_text_field_submits_the_whole_form() {
    let (mut doc, links) = build(
        "<!doctype html><title>One</title><body><form action=\"http://example.test/one\" \
         method=\"post\"><input type=\"text\" id=\"q\" name=\"q\" value=\"x\">\
         <select name=\"k\"><option value=\"a\" selected>A</option></select>\
         <input type=\"checkbox\" name=\"on\" value=\"1\" checked>\
         <input type=\"submit\" name=\"sent\" value=\"Go\"></form></body>",
    );
    click(&mut doc, "#q");
    assert!(
        links.take_last().is_none(),
        "clicking a field sends nothing"
    );
    press_enter(&mut doc);
    let request = links.take_last().expect("Enter submitted the form");
    assert_eq!(request.url.as_str(), "http://example.test/one");
    assert_eq!(post_body(&request), "q=x&k=a&on=1");
}

/// Enter submits a one-field form; a browser refuses the implicit submission of a form with no
/// submit button and more than one field that blocks it. An `input` with no `type` is a text field
/// and counts, which Blitz's own count (controls with a `type` attribute only) missed.
#[test]
fn enter_submits_a_one_field_form_and_refuses_a_two_field_one() {
    let (mut doc, links) = build(
        "<!doctype html><title>One</title><body>\
         <form action=\"http://example.test/one\" method=\"post\">\
         <input id=\"q\" name=\"q\" value=\"x\"></form>\
         <form action=\"http://example.test/two\" method=\"post\">\
         <input id=\"a\" name=\"a\" value=\"1\"><input id=\"b\" name=\"b\" value=\"2\"></form>\
         <form action=\"http://example.test/typed\" method=\"post\">\
         <input id=\"ta\" type=\"text\" name=\"a\" value=\"1\">\
         <input id=\"tb\" type=\"text\" name=\"b\" value=\"2\"></form></body>",
    );
    click(&mut doc, "#q");
    press_enter(&mut doc);
    let request = links
        .take_last()
        .expect("Enter submitted the one-field form");
    assert_eq!(request.url.as_str(), "http://example.test/one");
    assert_eq!(post_body(&request), "q=x");

    click(&mut doc, "#a");
    press_enter(&mut doc);
    assert!(
        links.take_last().is_none(),
        "a two-field form with no submit button submitted"
    );

    click(&mut doc, "#ta");
    press_enter(&mut doc);
    assert!(
        links.take_last().is_none(),
        "two typed fields with no submit button submitted"
    );
}

/// A form with a submit button still submits from a two-field Enter: the default button is what the
/// implicit submission activates, so the field count does not block it.
#[test]
fn a_two_field_form_with_a_submit_button_still_submits() {
    let (mut doc, links) = build(
        "<!doctype html><title>Button</title><body>\
         <form action=\"http://example.test/four\" method=\"post\">\
         <input id=\"a\" type=\"text\" name=\"a\" value=\"1\">\
         <input id=\"b\" type=\"text\" name=\"b\" value=\"2\">\
         <input type=\"submit\" name=\"go\" value=\"g\"></form></body>",
    );
    click(&mut doc, "#a");
    press_enter(&mut doc);
    let request = links
        .take_last()
        .expect("a form with a submit button submits");
    assert_eq!(request.url.as_str(), "http://example.test/four");
    assert_eq!(post_body(&request), "a=1&b=2");
}

/// A field that names another form with `form=` submits the form it names, not the one it sits in:
/// the Enter default action resolves the owner as a click's does.
#[test]
fn enter_in_a_field_that_names_another_form_submits_that_form() {
    let (mut doc, links) = build(
        "<!doctype html><title>Named</title><body>\
         <form id=\"outer\" action=\"http://example.test/outer\" method=\"post\">\
         <input id=\"far\" form=\"inner\" name=\"far\" value=\"1\">\
         <input name=\"near\" value=\"2\">\
         <input type=\"submit\" name=\"outgo\" value=\"o\"></form>\
         <form id=\"inner\" action=\"http://example.test/inner\" method=\"post\">\
         <input type=\"submit\" name=\"ingo\" value=\"i\"><input name=\"in\" value=\"3\"></form>\
         </body>",
    );
    click(&mut doc, "#far");
    press_enter(&mut doc);
    let request = links
        .take_last()
        .expect("Enter in the naming field submitted");
    assert_eq!(request.url.as_str(), "http://example.test/inner");
    assert_eq!(post_body(&request), "far=1&in=3");
}

/// The `submit` event follows the same owner: Enter in a field that names another form fires that
/// form's listener, not its ancestor's, so the page's handler sees the submission it will get.
#[test]
fn enter_fires_the_submit_event_on_the_form_the_field_names() {
    let (mut doc, links) = scripted(
        "<!doctype html><title>Named</title><body>\
         <form id=outer action=\"http://example.test/outer\" method=post>\
         <input id=far form=inner name=far value=1>\
         <input type=submit name=outgo value=o></form>\
         <form id=inner action=\"http://example.test/inner\" method=post>\
         <input type=submit name=ingo value=i><input name=in value=3></form>\
         <p id=ran></p><script>\
         document.getElementById('inner').addEventListener('submit', function () {\
           document.getElementById('ran').textContent = 'inner'; });\
         document.getElementById('outer').addEventListener('submit', function () {\
           document.getElementById('ran').textContent = 'outer'; });\
         </script></body>",
    );
    click(&mut doc, "#far");
    press_enter(&mut doc);
    let request = links.take_last().expect("Enter submitted the named form");
    assert_eq!(request.url.as_str(), "http://example.test/inner");
    assert_eq!(post_body(&request), "far=1&in=3");
    assert_eq!(
        doc.get_node(node(&doc, "#ran")).unwrap().text_content(),
        "inner",
        "the submit event ran on the wrong form"
    );
}

/// A hostile page cannot steer the decision: a `form=` that names something that is not a form falls
/// back to the field's ancestor instead of submitting the wrong one, a thousand hidden fields are
/// not blockers (only text-like inputs are), and two real fields among them still refuse. The walk
/// is the form's own controls, bounded like any other tree walk of a page this build accepted.
#[test]
fn a_bad_form_target_falls_back_and_hidden_fields_do_not_block() {
    let mut html = String::from(
        "<!doctype html><title>Hostile</title><body>\
         <form id=\"a\" action=\"http://example.test/a\"><input id=\"bad\" form=\"not-a-form\" name=\"q\" value=\"x\"></form>\
         <p id=\"not-a-form\"></p>\
         <form id=\"rich\" action=\"http://example.test/rich\"><input id=\"one\" name=\"q\" value=\"x\">",
    );
    for k in 0..1000 {
        html.push_str(&format!(
            "<input type=\"hidden\" name=\"h{k}\" value=\"v\">"
        ));
    }
    html.push_str(
        "</form><form id=\"two\" action=\"http://example.test/two\"><input id=\"t1\" name=\"a\" value=\"1\">",
    );
    for k in 0..1000 {
        html.push_str(&format!(
            "<input type=\"hidden\" name=\"h{k}\" value=\"v\">"
        ));
    }
    html.push_str("<input id=\"t2\" name=\"b\" value=\"2\"></form></body>");
    let (mut doc, links) = build(&html);

    click(&mut doc, "#bad");
    press_enter(&mut doc);
    let request = links
        .take_last()
        .expect("a form= naming no form still submitted the ancestor");
    assert_eq!(request.url.path(), "/a");

    click(&mut doc, "#one");
    press_enter(&mut doc);
    let request = links
        .take_last()
        .expect("hidden fields blocked a one-field form");
    assert_eq!(request.url.path(), "/rich");

    click(&mut doc, "#t1");
    press_enter(&mut doc);
    assert!(
        links.take_last().is_none(),
        "two text fields among hidden ones queued a submit"
    );
}

/// The shell's own activation of a focused submit button (Enter or Space, D61) takes the plain
/// document, so it bypasses `PageDoc::handle_ui_event` and must take the snapshot itself.
#[test]
fn activating_a_focused_submit_button_sends_the_whole_form() {
    let (mut doc, links) = page();
    let go = node(&doc, "#go");
    assert!(doc.set_focus_to(go), "the button takes focus");
    assert_eq!(
        meow_shell::interact::activate(&mut doc.inner_mut(), false),
        meow_shell::interact::Activation::Clicked
    );
    let request = links.take_last().expect("activating it submitted the form");
    assert_eq!(post_body(&request), BODY);
}

/// A click on a `<label>` is the click on the control it stands for, so the form that control belongs
/// to is the one whose fields are sent (R7). The label here sits in form A and names a submit
/// button in form B: before the fix the snapshot took the label's own form owner and posted A's field
/// to B's action.
#[test]
fn a_label_click_submits_the_form_its_control_belongs_to() {
    let (mut doc, links) = build(
        "<!doctype html><title>Labels</title><body>\
         <form id=\"a\" action=\"http://example.test/a\" method=\"post\">\
         <input type=\"hidden\" name=\"which\" value=\"from-a\">\
         <label id=\"la\" for=\"go-b\">submit b</label></form>\
         <form id=\"b\" action=\"http://example.test/b\" method=\"post\">\
         <input type=\"hidden\" name=\"which\" value=\"from-b\">\
         <input type=\"submit\" id=\"go-b\" name=\"go\" value=\"b-go\"></form></body>",
    );
    click(&mut doc, "#la");
    let request = links.take_last().expect("the label's control submitted");
    assert_eq!(request.url.as_str(), "http://example.test/b");
    assert_eq!(
        post_body(&request),
        "which=from-b&go=b-go",
        "the label's control's form, not the label's"
    );
}

/// A control that names the form with `form=` is sent even from outside it, in tree order, and a
/// control that belongs to no form is not (R7). The outsider here comes first in the document, so
/// this also pins the ordering the `form=` pass has to restore.
#[test]
fn a_control_that_names_the_form_from_outside_is_sent_in_tree_order() {
    let (mut doc, links) = build(
        "<!doctype html><title>Outside</title><body>\
         <input form=\"f\" name=\"early\" value=\"1\">\
         <input name=\"loose\" value=\"no-form\">\
         <form id=\"f\" action=\"http://example.test/f\" method=\"post\">\
         <input name=\"inside\" value=\"2\">\
         <input type=\"submit\" name=\"go\" value=\"g\"></form></body>",
    );
    click(&mut doc, "[type=submit]");
    let request = links.take_last().expect("the form submitted");
    assert_eq!(post_body(&request), "early=1&inside=2&go=g");
}

/// A control inside the form that also names it with `form=` is sent once, not twice (R7): the form's
/// own walk and the `form=` pass both reach it, and the snapshot drops the duplicate after the sort
/// instead of paying an ancestor walk per control to prevent it.
#[test]
fn a_control_that_names_its_own_form_is_sent_once() {
    let (mut doc, links) = build(
        "<!doctype html><title>Inside</title><body>\
         <form id=\"f\" action=\"http://example.test/f\" method=\"post\">\
         <input form=\"f\" name=\"a\" value=\"1\">\
         <input name=\"b\" value=\"2\">\
         <input type=\"submit\" name=\"go\" value=\"g\"></form></body>",
    );
    click(&mut doc, "[type=submit]");
    let request = links.take_last().expect("the form submitted");
    assert_eq!(post_body(&request), "a=1&b=2&go=g");
}

/// A control in a disabled `<fieldset>` is not successful, except inside that fieldset's first
/// `<legend>`; a fieldset that is not disabled changes nothing.
#[test]
fn a_disabled_fieldset_disables_its_controls_except_in_its_first_legend() {
    let (mut doc, links) = build(
        "<!doctype html><title>Fieldset</title><body>\
         <form action=\"http://example.test/f\" method=\"post\">\
         <fieldset disabled>\
         <legend><input name=\"legend\" value=\"1\"></legend>\
         <legend><input name=\"second\" value=\"2\"></legend>\
         <div><input name=\"inner\" value=\"3\"></div>\
         </fieldset>\
         <fieldset><input name=\"live\" value=\"4\"></fieldset>\
         <input name=\"outside\" value=\"5\">\
         <input type=\"submit\" name=\"go\" value=\"g\"></form></body>",
    );
    click(&mut doc, "[type=submit]");
    let request = links.take_last().expect("the form submitted");
    assert_eq!(post_body(&request), "legend=1&live=4&outside=5&go=g");
}

/// An `<object>` is a listed element: it contributes its name and its `value` attribute — empty when
/// the attribute is absent — in tree order, and never its fallback text (the old IE `name=fallback`
/// bug). An object without a name contributes nothing.
#[test]
fn an_object_sends_its_value_attribute_and_never_its_fallback() {
    let (mut doc, links) = build(
        "<!doctype html><title>Object</title><body>\
         <form action=\"http://example.test/o\" method=\"post\">\
         <object name=\"plug\" value=\"v\">fallback words</object>\
         <object name=\"bare\">more fallback</object>\
         <object>unnamed fallback</object>\
         <input type=\"submit\" name=\"go\" value=\"g\"></form></body>",
    );
    click(&mut doc, "[type=submit]");
    let request = links.take_last().expect("the form submitted");
    assert_eq!(
        post_body(&request),
        "plug=v&bare=&go=g",
        "an object must post its value attribute, never its fallback text"
    );
}

/// An object is filtered like every other control: the one inside a disabled `<fieldset>` is not
/// sent, the one outside it is.
#[test]
fn an_object_in_a_disabled_fieldset_is_not_sent() {
    let (mut doc, links) = build(
        "<!doctype html><title>Object</title><body>\
         <form action=\"http://example.test/f\" method=\"post\">\
         <fieldset disabled><object name=\"off\" value=\"x\">off fallback</object></fieldset>\
         <object name=\"on\" value=\"y\">on fallback</object>\
         <input type=\"submit\" name=\"go\" value=\"g\"></form></body>",
    );
    click(&mut doc, "[type=submit]");
    let request = links.take_last().expect("the form submitted");
    assert_eq!(
        post_body(&request),
        "on=y&go=g",
        "a disabled fieldset did not drop its object"
    );
}

/// A textarea's line break goes out as CRLF (`%0D%0A`), as the HTML standard says.
#[test]
fn a_textarea_line_break_is_posted_as_crlf() {
    let (mut doc, links) = build(
        "<!doctype html><title>Newline</title><body>\
         <form action=\"http://example.test/f\" method=\"post\">\
         <textarea name=\"t\">a&#10;b</textarea>\
         <input type=\"submit\" name=\"go\" value=\"g\"></form></body>",
    );
    click(&mut doc, "[type=submit]");
    let request = links.take_last().expect("the form submitted");
    assert_eq!(post_body(&request), "t=a%0D%0Ab&go=g");
}

/// A page with a script engine, laid out: `build` makes a document with no engine, and a
/// `form.submit()` can only be queued by a script.
fn scripted(html: &str) -> (PageDoc, LinkNav) {
    let mut doc = meow_shell::build_page(html, "http://example.test/page.html", None);
    let links = LinkNav::new(|| {});
    doc.set_navigation_provider(Arc::new(links.clone()));
    doc.deliver_pending_navigation(&links);
    doc.viewport_mut().window_size = (800, 600);
    doc.resolve_frame(blitz_traits::time::Timestamp::ZERO);
    (doc, links)
}

/// The submit the page's script queued, played by the shell's tick.
fn queued_submit(doc: &mut PageDoc, links: &LinkNav) -> NavRequest {
    assert!(
        doc.tick(std::time::Instant::now() + std::time::Duration::from_secs(1)),
        "the script did not run"
    );
    links
        .take_last_for(doc.id())
        .expect("form.submit() queued no navigation")
}

/// `form.submit()` submits with no submitter: every successful control goes, the submit button's own
/// name/value does not, and the `submit` event this primitive does not fire never reaches the form.
#[test]
fn a_scripted_form_submit_sends_the_whole_form_and_fires_no_submit_event() {
    let (mut doc, links) = scripted(
        "<!doctype html><title>Script</title><body>\
         <form id=f action=\"http://example.test/out\" method=post>\
         <input type=hidden name=hid value=h><input name=user value=alice>\
         <input type=checkbox name=cc value=yes checked>\
         <input name=skip value=x disabled><input value=unnamed>\
         <select name=size><option value=s selected>Small</option></select>\
         <textarea name=note>hello world</textarea>\
         <button type=submit id=go name=go value=save>Save</button></form><p id=ran></p><script>\
         document.getElementById('f').addEventListener('submit', function () {\
           document.getElementById('ran').textContent = 'ran'; });\
         setTimeout(function () { document.getElementById('f').submit(); }, 0);\
         </script></body>",
    );
    let request = queued_submit(&mut doc, &links);
    let (content_type, body) = request.post.expect("a submit is a POST");
    assert_eq!(content_type, "application/x-www-form-urlencoded");
    assert_eq!(
        String::from_utf8_lossy(&body),
        "hid=h&user=alice&cc=yes&size=s&note=hello+world"
    );
    assert!(!request.new_tab);
    let ran = doc.get_node(node(&doc, "#ran")).unwrap().text_content();
    assert_eq!(ran, "", "submit() fired the form's submit event");
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// A scripted submit stays in place even when the form's own `target` is `_blank`: tabs are the user's
/// action, as they are for `location.href`, so a timer cannot open background tabs.
#[test]
fn a_scripted_submit_to_a_blank_target_stays_in_place() {
    let (mut doc, links) = scripted(
        "<!doctype html><title>Blank</title><body>\
         <form id=f action=\"http://example.test/out\" method=post target=_blank>\
         <input name=user value=alice></form><script>\
         setTimeout(function () { document.getElementById('f').submit(); }, 0);</script></body>",
    );
    let id = doc.id();
    let request = queued_submit(&mut doc, &links);
    assert!(
        !request.new_tab,
        "a scripted submit opened a background tab"
    );
    assert_eq!(doc.id(), id, "the page on screen was replaced");
    assert!(doc.get_element_by_id("f").is_some());
}

/// A form that is gone by the time the tick plays the queue sends nothing: the node no longer
/// resolves, so there is no data set and no navigation.
#[test]
fn a_scripted_submit_of_a_form_removed_before_the_tick_sends_nothing() {
    let (mut doc, links) = scripted(
        "<!doctype html><title>Gone</title><body>\
         <form id=f action=\"http://example.test/out\" method=post>\
         <input name=user value=alice></form><script>\
         setTimeout(function () { const f = document.getElementById('f');\
           f.submit(); f.remove(); }, 0);</script></body>",
    );
    assert!(
        doc.tick(std::time::Instant::now() + std::time::Duration::from_secs(1)),
        "the script did not run"
    );
    assert!(
        links.take_last_for(doc.id()).is_none(),
        "a form removed before the tick still sent"
    );
}

/// `form.requestSubmit()` with no argument uses the form's first submit button: its name and value go
/// out, and its `formaction`/`formmethod` override the form's, exactly as a click on it would.
#[test]
fn request_submit_uses_the_default_buttons_action_and_method() {
    let (mut doc, links) = scripted(
        "<!doctype html><title>Default</title><body>\
         <form id=f action=\"http://example.test/base\" method=get>\
         <input name=user value=alice>\
         <button id=go name=go value=save formaction=\"http://example.test/other\"\
          formmethod=post>Save</button></form><script>\
         setTimeout(function () { document.getElementById('f').requestSubmit(); }, 0);\
         </script></body>",
    );
    let request = queued_submit(&mut doc, &links);
    assert_eq!(request.url.as_str(), "http://example.test/other");
    let (content_type, body) = request
        .post
        .expect("the button's formmethod=post was ignored");
    assert_eq!(content_type, "application/x-www-form-urlencoded");
    assert_eq!(String::from_utf8_lossy(&body), "user=alice&go=save");
}

/// An explicit submitter wins over the form's first button, including its own action.
#[test]
fn request_submit_with_an_explicit_submitter_uses_that_button() {
    let (mut doc, links) = scripted(
        "<!doctype html><title>Explicit</title><body>\
         <form id=f action=\"http://example.test/base\" method=post>\
         <input name=user value=alice>\
         <button id=one name=one value=1 formaction=\"http://example.test/one\">One</button>\
         <button id=two name=two value=2 formaction=\"http://example.test/two\">Two</button>\
         </form><script>\
         setTimeout(function () { document.getElementById('f').requestSubmit(document.getElementById('two')); }, 0);\
         </script></body>",
    );
    let request = queued_submit(&mut doc, &links);
    assert_eq!(request.url.as_str(), "http://example.test/two");
    let (_, body) = request.post.expect("the form is a POST");
    assert_eq!(String::from_utf8_lossy(&body), "user=alice&two=2");
}

/// The submit event runs once, at the form, with this submitter, and preventDefault leaves no request.
#[test]
fn a_prevented_request_submit_sends_nothing_and_the_event_names_the_submitter() {
    let (mut doc, links) = scripted(
        "<!doctype html><title>Prevent</title><body>\
         <form id=f action=\"http://example.test/out\" method=post>\
         <button id=go name=go value=save>Save</button></form><p id=ran></p><script>\
         var n = 0, f = document.getElementById('f');\
         f.addEventListener('submit', function (e) {\
           n++; document.getElementById('ran').textContent = n + ':' + (e.submitter ? e.submitter.id : 'none');\
           e.preventDefault(); });\
         setTimeout(function () { f.requestSubmit(); }, 0);\
         </script></body>",
    );
    assert!(
        doc.tick(std::time::Instant::now() + std::time::Duration::from_secs(1)),
        "the script did not run"
    );
    assert!(
        links.take_last_for(doc.id()).is_none(),
        "a prevented requestSubmit still sent"
    );
    assert_eq!(
        doc.get_node(node(&doc, "#ran")).unwrap().text_content(),
        "1:go"
    );
}

/// A form with no submit button still submits: there is no submitter to add, but the data set and
/// the navigation are the form's own.
#[test]
fn request_submit_without_a_submit_button_still_queues() {
    let (mut doc, links) = scripted(
        "<!doctype html><title>NoButton</title><body>\
         <form id=f action=\"http://example.test/plain\" method=get>\
         <input name=user value=alice></form><script>\
         setTimeout(function () { document.getElementById('f').requestSubmit(); }, 0);\
         </script></body>",
    );
    let request = queued_submit(&mut doc, &links);
    assert!(request.post.is_none(), "a GET form grew a body");
    assert_eq!(
        request.url.as_str(),
        "http://example.test/plain?user=alice",
        "the form data set did not reach the URL"
    );
}

/// A submitter must be a submit button owned by the form: a text input, a disabled button or a
/// button from nowhere throws TypeError and queues nothing.
#[test]
fn request_submit_rejects_a_submitter_it_cannot_use() {
    let (mut doc, links) = scripted(
        "<!doctype html><title>Bad</title><body>\
         <form id=f action=\"http://example.test/out\" method=post>\
         <input id=t name=t value=x>\
         <button id=d disabled>Off</button>\
         <button id=go name=go value=save>Go</button></form><script>\
         var f = document.getElementById('f'), out = [];\
         for (const el of [document.getElementById('t'), document.getElementById('d'),\
                           document.createElement('button')]) {\
           try { f.requestSubmit(el); out.push('no throw'); } catch (e) { out.push(e.name); }\
         }\
         try { f.requestSubmit(document.getElementById('go')); out.push('ok'); }\
         catch (e) { out.push(e.name); }\
         document.title = out.join('|');\
         </script></body>",
    );
    doc.tick(std::time::Instant::now() + std::time::Duration::from_secs(1));
    let request = links
        .take_last_for(doc.id())
        .expect("the valid submitter queued nothing");
    assert_eq!(request.url.as_str(), "http://example.test/out");
    let (_, body) = request.post.expect("the form is a POST");
    assert_eq!(String::from_utf8_lossy(&body), "t=x&go=save");
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
    assert_eq!(
        doc.find_title_node().unwrap().text_content(),
        "TypeError|TypeError|TypeError|ok"
    );
}

/// Press one character as Blitz's text editing expects it: the key carries its text.
fn type_char(doc: &mut PageDoc, c: char) {
    let key = c.to_string();
    let code = if c == ' ' {
        "Space".to_owned()
    } else {
        format!("Key{}", c.to_ascii_uppercase())
    };
    let text = (key.chars().count() == 1).then(|| key.as_str().into());
    let event = |state| BlitzKeyEvent {
        key: key.parse().unwrap(),
        code: code.parse().unwrap(),
        modifiers: Modifiers::empty(),
        location: Default::default(),
        is_auto_repeating: false,
        is_composing: false,
        state,
        text: text.clone(),
    };
    doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyDown(event(
        KeyState::Pressed,
    ))));
    doc.handle_ui_event(UiEvent::untimed(UiEventData::KeyUp(event(
        KeyState::Released,
    ))));
}

fn text_of(doc: &BaseDocument, selector: &str) -> String {
    doc.get_node(node(doc, selector))
        .map(|n| n.text_content())
        .unwrap_or_default()
}

/// A page whose controls are changed, then `form.reset()` runs from a second timer and records what
/// every control reads afterwards, along with the event's shape and the default members.
#[test]
fn a_form_reset_restores_every_control_from_its_markup_default() {
    let (mut doc, _links) = scripted(
        "<!doctype html><title>Reset</title><body>\
         <form id=f>\
         <input id=user name=user value=alice>\
         <input type=checkbox id=cc name=cc checked>\
         <input type=radio id=free name=plan value=free>\
         <input type=radio id=pro name=plan value=pro checked>\
         <select id=size name=size><option value=s selected>Small</option>\
           <option value=m>Medium</option><option value=l>Large</option></select>\
         <textarea id=note name=note>hello world</textarea></form>\
         <p id=event></p><p id=seen></p><script>\
         setTimeout(function () { document.getElementById('size').value = 'l'; }, 0);\
         setTimeout(function () {\
           var f = document.getElementById('f');\
           f.addEventListener('reset', function (e) {\
             document.getElementById('event').textContent = e.bubbles + ',' + e.cancelable; });\
           f.reset();\
           document.getElementById('seen').textContent = [\
             document.getElementById('user').value,\
             document.getElementById('cc').checked,\
             document.getElementById('free').checked,\
             document.getElementById('pro').checked,\
             document.getElementById('size').value,\
             document.getElementById('note').value,\
             document.getElementById('user').defaultValue,\
             document.getElementById('cc').defaultChecked].join('|');\
         }, 2000);</script></body>",
    );
    let t0 = std::time::Instant::now();
    assert!(
        doc.tick(t0 + std::time::Duration::from_secs(1)),
        "the first timer did not run"
    );
    click(&mut doc, "#user");
    type_char(&mut doc, 'x');
    click(&mut doc, "#note");
    type_char(&mut doc, 'y');
    click(&mut doc, "#cc");
    click(&mut doc, "#free");
    assert!(
        doc.tick(t0 + std::time::Duration::from_secs(3)),
        "the reset timer did not run"
    );
    assert_eq!(
        text_of(&doc, "#seen"),
        "alice|true|false|true|s|hello world|alice|true",
        "every control must be back at its markup default"
    );
    assert_eq!(text_of(&doc, "#event"), "true,true");
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// A `reset` listener that calls `preventDefault` stops the reset: the typed value, the unchecked box
/// and the chosen option all stay as they were.
#[test]
fn a_prevented_reset_leaves_every_control_alone() {
    let (mut doc, _links) = scripted(
        "<!doctype html><title>Cancel</title><body>\
         <form id=f>\
         <input id=user name=user value=alice>\
         <input type=checkbox id=cc name=cc checked>\
         <select id=size name=size><option value=s selected>Small</option>\
           <option value=l>Large</option></select></form><p id=seen></p><script>\
         setTimeout(function () {\
           var f = document.getElementById('f');\
           document.getElementById('size').value = 'l';\
           f.addEventListener('reset', function (e) { e.preventDefault(); });\
           f.reset();\
           document.getElementById('seen').textContent = [\
             document.getElementById('user').value,\
             document.getElementById('cc').checked,\
             document.getElementById('size').value].join('|');\
         }, 1000);</script></body>",
    );
    click(&mut doc, "#user");
    type_char(&mut doc, 'x');
    click(&mut doc, "#cc");
    assert!(
        doc.tick(std::time::Instant::now() + std::time::Duration::from_secs(2)),
        "the reset timer did not run"
    );
    assert_eq!(text_of(&doc, "#seen"), "alicex|false|l");
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// A `reset` listener that calls `form.reset()` again must not re-enter the reset it is already
/// inside: a browser's "locked for reset" flag makes the inner call a no-op, and without it the
/// recursion runs until the engine runs out of stack.
#[test]
fn a_reset_listener_cannot_reenter_the_reset() {
    let (mut doc, _links) = scripted(
        "<!doctype html><title>Reset</title><body><form id=f><input id=user name=user value=alice></form>\
         <p id=log></p><p id=seen></p><script>\
         setTimeout(function () {\
           var f = document.getElementById('f'), n = 0;\
           f.addEventListener('reset', function () { n += 1; f.reset(); });\
           f.reset();\
           document.getElementById('log').textContent = String(n);\
           document.getElementById('seen').textContent = document.getElementById('user').value;\
         }, 0);</script></body>",
    );
    assert!(
        doc.tick(std::time::Instant::now() + std::time::Duration::from_secs(1)),
        "the timer did not run"
    );
    assert_eq!(
        text_of(&doc, "#log"),
        "1",
        "the listener re-entered the reset it was inside"
    );
    assert_eq!(text_of(&doc, "#seen"), "alice");
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// `input.value = 'bob'` from script must not overwrite the markup default: `defaultValue` and
/// `form.reset()` still restore the `value` attribute the page was parsed with.
#[test]
fn a_script_value_write_keeps_the_markup_default() {
    let (mut doc, _links) = scripted(
        "<!doctype html><title>Reset</title><body><form id=f><input id=user name=user value=alice></form>\
         <p id=seen></p><script>\
         setTimeout(function () {\
           var u = document.getElementById('user');\
           u.value = 'bob';\
           var after = [u.value, u.defaultValue].join('|');\
           document.getElementById('f').reset();\
           document.getElementById('seen').textContent =\
             after + '|' + [u.value, u.defaultValue].join('|');\
         }, 0);</script></body>",
    );
    assert!(
        doc.tick(std::time::Instant::now() + std::time::Duration::from_secs(1)),
        "the timer did not run"
    );
    assert_eq!(
        text_of(&doc, "#seen"),
        "bob|alice|alice|alice",
        "a script write became the markup default"
    );
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// A hidden input's value mode is "default": a script write sets the content attribute, so the write
/// *is* the markup default. A reset must leave it alone — the token a page puts into a hidden field
/// before submitting is the token the server has to receive.
#[test]
fn a_script_write_to_a_default_mode_input_survives_a_reset() {
    let (mut doc, _links) = scripted(
        "<!doctype html><title>Reset</title><body><form id=f>\
         <input type=hidden id=h name=h value=a></form>\
         <p id=seen></p><script>\
         setTimeout(function () {\
           var h = document.getElementById('h');\
           h.value = 'b';\
           document.getElementById('f').reset();\
           document.getElementById('seen').textContent = [h.value, h.defaultValue].join('|');\
         }, 0);</script></body>",
    );
    assert!(
        doc.tick(std::time::Instant::now() + std::time::Duration::from_secs(1)),
        "the timer did not run"
    );
    assert_eq!(
        text_of(&doc, "#seen"),
        "b|b",
        "a reset undid the script's write to a hidden input"
    );
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// `setAttribute('value', …)` and `removeAttribute('value')` are the markup default once a script has
/// saved one: `defaultValue` and a reset must follow the attribute, not the stale saved value.
#[test]
fn writing_the_value_attribute_updates_the_saved_default() {
    let (doc, _links) = scripted(
        "<!doctype html><title>Reset</title><body><form id=f>\
         <input id=t name=t value=a></form><p id=seen></p><script>\
         var f = document.getElementById('f');\
         var t = document.getElementById('t');\
         t.value = 'typed';\
         t.setAttribute('value', 'c');\
         f.reset();\
         var set = t.value + ',' + t.defaultValue;\
         t.value = 'typed2';\
         t.removeAttribute('value');\
         f.reset();\
         document.getElementById('seen').textContent = set + '|' + t.value + ',' + t.defaultValue;\
         </script></body>",
    );
    assert_eq!(
        text_of(&doc, "#seen"),
        "c,c|,",
        "setAttribute/removeAttribute('value') must update the saved markup default a reset restores"
    );
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// A default-mode `defaultValue` write clears a stash saved in text mode, so switching back to
/// `type=text` does not resurrect the old default.
#[test]
fn a_default_value_write_in_hidden_mode_clears_the_stale_stash() {
    let (doc, _links) = scripted(
        "<!doctype html><title>Reset</title><body><form id=f><input id=u name=u value=zed></form>\
         <p id=seen></p><script>\
         var f = document.getElementById('f');\
         var u = document.getElementById('u');\
         u.value = 'w';\
         u.setAttribute('type', 'hidden');\
         u.defaultValue = 'd';\
         u.setAttribute('type', 'text');\
         f.reset();\
         document.getElementById('seen').textContent = u.value + ',' + u.defaultValue;\
         </script></body>",
    );
    assert_eq!(
        text_of(&doc, "#seen"),
        "d,d",
        "a stale text-mode stash must not survive a defaultValue write in default mode"
    );
}

/// A default-mode input (`hidden`, `submit`, …) keeps its state in the `value` attribute, so
/// `defaultValue` and `value` must agree after a reset: a `defaultValue` write first must not leave a
/// stash a later `value` write overtakes, and a text input's stale stash must not be restored once the
/// input is switched to a default-mode type.
#[test]
fn default_mode_inputs_reset_to_the_last_written_value() {
    let (doc, _links) = scripted(
        "<!doctype html><title>Reset</title><body><form id=f>\
         <input type=hidden id=h name=h>\
         <input id=t name=t value=alice>\
         <input id=u name=u value=zed></form>\
         <p id=seen></p><script>\
         var f = document.getElementById('f');\
         function read(id) { var e = document.getElementById(id); return e.value + ',' + e.defaultValue; }\
         var h = document.getElementById('h');\
         h.defaultValue = 'x';\
         h.value = 'y';\
         f.reset();\
         var hidden = read('h');\
         var t = document.getElementById('t');\
         t.value = 'typed';\
         f.reset();\
         var text = read('t');\
         var u = document.getElementById('u');\
         u.value = 'written';\
         u.setAttribute('type', 'hidden');\
         f.reset();\
         var switched = read('u');\
         document.getElementById('seen').textContent = [hidden, text, switched].join('|');\
         </script></body>",
    );
    assert_eq!(
        text_of(&doc, "#seen"),
        "y,y|alice,alice|written,written",
        "a default-mode input must reset to its last written value"
    );
    assert!(
        doc.take_js_errors().is_empty(),
        "{:?}",
        doc.take_js_errors()
    );
}

/// What a `<textarea>` holds, as the editor keeps it.
fn textarea_text(doc: &PageDoc, selector: &str) -> String {
    doc.get_node(node(doc, selector))
        .and_then(|n| n.element_data())
        .and_then(|el| el.text_input_data())
        .map(|input| input.editor.text().to_string())
        .expect("a textarea")
}

/// Enter in a `<textarea>` is a newline, not an implicit submission — even with a script engine on
/// the page, the case where the engine's handler used to take every Enter nobody had prevented.
#[test]
fn enter_in_a_textarea_on_a_scripted_page_types_a_newline_and_submits_nothing() {
    let (mut doc, links) = scripted(
        "<!doctype html><title>Textarea</title><body>\
         <form action=\"http://example.test/t\" method=post>\
         <textarea id=ta name=t></textarea></form>\
         <textarea id=free></textarea><script></script></body>",
    );
    click(&mut doc, "#ta");
    press_enter(&mut doc);
    assert!(
        links.take_last().is_none(),
        "Enter in a textarea submitted its form"
    );
    assert_eq!(textarea_text(&doc, "#ta"), "\n");
    click(&mut doc, "#free");
    press_enter(&mut doc);
    assert_eq!(textarea_text(&doc, "#free"), "\n");
}

/// A label that wraps its own submit control activates it once and finishes: Blitz handed the click
/// back to the input from the input's own walk, so one click recursed until the stack ran out
/// (`<label><input type=submit></label>` could take the whole browser down). A label wrapping a
/// control with no default action of its own (`<input type=range>`) returns the same way.
#[test]
fn a_click_on_a_label_wrapping_its_control_submits_once_and_finishes() {
    let (mut doc, links) = build(
        "<!doctype html><title>l</title><body>\
         <form action=\"http://example.test/ok\" method=\"post\">\
         <label id=l>go <input id=t type=submit name=t value=x></label></form></body>",
    );
    click(&mut doc, "#l");
    let request = links
        .take_last_for(doc.id())
        .expect("the click submitted nothing");
    assert_eq!(request.url.as_str(), "http://example.test/ok");
    assert!(request.post.is_some(), "the submit was not a POST");
    assert!(
        links.take_last_for(doc.id()).is_none(),
        "the click submitted more than once"
    );
}

#[test]
fn a_click_on_a_label_wrapping_a_control_with_no_action_finishes() {
    let (mut doc, links) = build(
        "<!doctype html><title>r</title><body><label id=l>x <input id=r type=range></label></body>",
    );
    click(&mut doc, "#l");
    assert!(
        links.take_last_for(doc.id()).is_none(),
        "a click on a range label queued a navigation"
    );
}

/// Two labels bound to each other's control, each control with no default action of its own: one
/// click hopped from label A to B's input, up to label B, and back to A's input until the stack ran
/// out. A label ignores the synthetic click a label sent, so the walk crosses at most once.
#[test]
fn a_click_between_two_labels_bound_to_each_others_control_finishes() {
    let (mut doc, links) = build(
        "<!doctype html><title>l</title><body>\
         <label id=la for=b>A <input id=a type=range></label>\
         <label id=lb for=a>B <input id=b type=range></label></body>",
    );
    click(&mut doc, "#la");
    assert!(
        links.take_last_for(doc.id()).is_none(),
        "a click on a range label queued a navigation"
    );
}

/// The same cycle with a submit control in each form: the click returns, and only the control the
/// first hop reached submits — its own form's action, once.
#[test]
fn a_click_between_two_labels_submits_the_first_hops_control_once() {
    let (mut doc, links) = build(
        "<!doctype html><title>l</title><body>\
         <form action=\"http://example.test/a\">\
         <label id=la for=b>A <input id=a type=submit name=ga value=x></label></form>\
         <form action=\"http://example.test/b\">\
         <label id=lb for=a>B <input id=b type=submit name=gb value=x></label></form></body>",
    );
    click(&mut doc, "#la");
    let request = links
        .take_last_for(doc.id())
        .expect("the click submitted nothing");
    assert_eq!(
        request.url.as_str(),
        "http://example.test/b?gb=x",
        "the label's control's form submitted"
    );
    assert!(
        links.take_last_for(doc.id()).is_none(),
        "the click submitted more than once"
    );
}

/// A link inside a label whose control is a submit button: Blitz's walk stops at the `<a href>` and
/// navigates, so the label's submit must not be held back — the link's own action wins.
#[test]
fn a_click_on_a_link_inside_a_label_follows_the_link() {
    let (mut doc, links) = build(
        "<!doctype html><title>l</title><body>\
         <form action=\"http://example.test/f\" method=\"post\">\
         <label for=go><a id=l href=\"http://example.test/l\">terms</a></label>\
         <input id=go type=submit name=go value=x></form></body>",
    );
    click(&mut doc, "#l");
    let requests = links.take();
    assert_eq!(requests.len(), 1, "the click queued more than the link");
    assert_eq!(requests[0].url.as_str(), "http://example.test/l");
}

/// The first `<summary>` of a `<details>` toggles it, which is where Blitz's walk stops; a label
/// around them does not turn the click into a form submit.
#[test]
fn a_click_on_a_first_summary_inside_a_label_does_not_submit() {
    let (mut doc, links) = build(
        "<!doctype html><title>l</title><body>\
         <form action=\"http://example.test/f\" method=\"post\">\
         <label for=go><details><summary id=s>more</summary>x</details></label>\
         <input id=go type=submit name=go value=x></form></body>",
    );
    click(&mut doc, "#s");
    assert!(
        links.take().is_empty(),
        "a summary click submitted the form"
    );
}

/// A label binds its first labelable control, the `<input type=button>` here; the submit inside the
/// same label still submits when clicked, rather than being searched for from the bound control.
#[test]
fn a_click_on_a_submit_beside_a_button_in_its_label_submits() {
    let (mut doc, links) = build(
        "<!doctype html><title>l</title><body>\
         <form action=\"http://example.test/go\">\
         <label><input type=button value=b><input id=go type=submit name=go value=x></label>\
         </form></body>",
    );
    click(&mut doc, "#go");
    let request = links.take_last().expect("the click submitted nothing");
    assert_eq!(request.url.as_str(), "http://example.test/go?go=x");
}
