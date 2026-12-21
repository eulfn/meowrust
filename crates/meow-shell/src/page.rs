//! A page's document plus its JavaScript engine (M6 part 2, D27). `PageDoc` is what the window shows: it
//! implements `Document` by delegating to the parsed document, but routes every UI event through a Blitz
//! `EventHandler` that feeds the page's listeners, gives the event loop a timer tick, and settles the
//! page's `fetch()`es when their responses arrive.

use std::cell::Cell;
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use blitz_dom::{
    BaseDocument, DocGuard, DocGuardMut, Document, DocumentConfig, EventDriver, EventHandler,
    LocalName, QualName, node::SpecialElementData, ns, traversal::AncestorTraverser,
};
use blitz_html::HtmlDocument;
use blitz_traits::events::{
    BlitzPointerEvent, BlitzWheelDelta, BlitzWheelEvent, DomEvent, DomEventData, EventState,
    MouseEventButton, UiEvent, UiEventData,
};
use blitz_traits::node_id::NodeId;
use blitz_traits::time::Timestamp;
use meow_js::{Js, ScrollRequest, Val};

use crate::smooth_scroll::ScrollAnimator;

use crate::MainBudget;
use crate::depth;
use crate::file_picker::{self, PickRequest, Picked};
use crate::interact::{
    Activation, LinkNav, NavRequest, Planned, Scroll, apply_scroll, blank_click,
    clear_form_snapshot, click_submit_actions, enter_form, enter_submit_action,
    form_action_allowed, implicit_submission_blocked, new_tab_link_at, plan_activation,
    queue_enter_submit, queue_file_form, queue_form_submit, scroll_to_xy, snapshot_form,
    submit_click_default, submit_image, toggles,
};
use crate::nav::CertPage;

/// How often the event loop re-checks a `fetch()` in flight: the request runs on its own thread and has
/// no way to wake the loop, so [`PageDoc::next_timer`] hands the loop a deadline this far out while one
/// is pending (D47).
const FETCH_POLL: Duration = Duration::from_millis(5);

/// How many script-made clicks [`PageDoc::drain_clicks`] plays in one second. Two handlers that
/// `click()` each other queue the next click when the previous one plays, so without a bound the window
/// plays one more click every tick, forever (review of 618fa1e). A browser stops an endless chain by
/// ending the task; this loop runs across ticks, so it counts instead. One `click()` is never cut.
const MAX_SCRIPT_CLICKS_PER_SECOND: usize = 64;

thread_local! {
    /// The checked state of the control the click being handled is about to toggle, read after the
    /// page's click listeners ran and before Blitz's default action flips it. The `input` Blitz
    /// queues for that flip then fires `change` only when the state read back moved, so a radio
    /// click on the radio already checked (or the group's other radios) stays silent.
    static BEFORE_TOGGLE: Cell<Option<(NodeId, bool)>> = const { Cell::new(None) };
    /// Set when the page cancelled the press's `pointerdown`: the press's `mousedown` and `mouseup`
    /// are then held back, as Pointer Events requires, and the `pointerup` clears it. The click
    /// still fires.
    static MOUSE_HELD_BACK: Cell<bool> = const { Cell::new(false) };
    /// The target of the click being handled, set when the page's listeners let it go through: its
    /// default action may open a file input's picker (A file input asks the user for its files).
    static CLICK_THROUGH: Cell<Option<NodeId>> = const { Cell::new(None) };
}

pub struct PageDoc {
    html: HtmlDocument,
    js: Option<Js>,
    /// The navigations this page's own scripts asked for while it was built, before the window had a
    /// `LinkNav` to queue them in (S11/B2, KNOWN_ISSUES). Each carries its script marks.
    /// [`PageDoc::deliver_pending_navigation`] hands them to the window's queue once it is installed.
    pending_navigation: Vec<NavRequest>,
    /// Set while [`PageDoc::drain_clicks`] is playing script clicks, so a click a listener asks for
    /// joins the loop instead of recursing (a page that clicks itself could grow the stack without
    /// bound).
    clicking: bool,
    /// Script clicks played in the second that began at the instant, and that instant: the budget
    /// [`MAX_SCRIPT_CLICKS_PER_SECOND`] spends and refills.
    click_window: (Option<Instant>, usize),
    /// Set when this document is a certificate-error page (D81): what its "Continue anyway" would
    /// accept. It travels with the document, so the shell never has a second copy to keep in step
    /// with the tab, the history stack or a document swap.
    certificate: Option<CertPage>,
    /// Makes the config this page was built with, so the refusal page that replaces it from a timer or an
    /// event has the same base, providers and shell (P2-12). `None` for a document built by hand.
    config: Option<Box<dyn Fn() -> DocumentConfig>>,
    /// The engine's [`Js::tree_changes`] when the tree was last measured (P2-8); `None` until the first
    /// measure, so a document built anywhere is measured once before it is trusted.
    measured: Option<u64>,
    /// The policy this page was built with (S13), kept so a style a script adds after the build-time
    /// scrub can be held to the same rule. `None` for a document built by hand or with no policy.
    policy: Option<meow_net::ScriptPolicy>,
    /// Set while the document's scripts have not run (F019 step 2): the build prepared the engine and
    /// left them due, and [`PageDoc::run_scripts`] is the one call that runs them. Every build entry
    /// point calls it before returning its page; a window that paints first calls it on the next turn.
    scripts_due: bool,
    /// The temporary queue the build installed as the document's navigation provider, waiting for the
    /// scripts it was made for: [`PageDoc::run_scripts`] takes the load-time navigations from it into
    /// `pending_navigation`. `None` once the scripts have run, and for a document built by hand.
    nav_queue: Option<LinkNav>,
    /// The main document's node-budget bookkeeping, held until the scripts have run, so the adjust that
    /// gives back what the tree did not use happens where the scripts do.
    budget: Option<MainBudget>,
    /// The viewport offset the page's last `scroll` event reported, so a move made outside the
    /// shell's own scroll (a wheel, which blitz-dom applies, or a fling it animates) is reported once.
    scroll_reported: (f64, f64),
    /// The viewport's running glide, if one runs (Smooth scrolling is the shell's).
    glide: Option<Glide>,
    /// The running glides of element scroll containers, one per box (Box scrolls glide).
    box_glides: Vec<(NodeId, Glide)>,
    /// The viewport's size in CSS pixels as the page last heard it: `resize` fires when it differs.
    /// `None` until the first tick, which only records it, so a page hears no resize for the size it
    /// was built with.
    css_size: Option<(f64, f64)>,
    /// The window-clock time of the last pointer move the page heard, and whether the move being
    /// handled now goes to the page: moves closer than [`MOVE_GAP`] are dropped, as a browser
    /// coalesces them to its frames, and a move's `mousemove` follows its `pointermove`.
    moves: Cell<(Option<Timestamp>, bool)>,
    /// A file input whose picker found no chooser to ask: the window asks for a path in the address
    /// field and hands it to [`PageDoc::attach_files`].
    file_prompt: Option<FilePrompt>,
}

/// A file input waiting for a path typed in the address field, when no chooser can answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilePrompt {
    /// The input the path is for.
    pub input: NodeId,
    /// It has `multiple`: the field may name more than one file.
    pub multiple: bool,
}

/// The shortest gap between two pointer moves the page hears: one a frame at 60 Hz. A pointer
/// can report a thousand moves a second, and each is a call into the page's script.
const MOVE_GAP: Duration = Duration::from_millis(16);

impl PageDoc {
    pub fn new(html: HtmlDocument, js: Option<Js>) -> Self {
        Self {
            html,
            js,
            pending_navigation: Vec::new(),
            clicking: false,
            click_window: (None, 0),
            certificate: None,
            config: None,
            measured: None,
            policy: None,
            scripts_due: false,
            nav_queue: None,
            budget: None,
            scroll_reported: (0.0, 0.0),
            glide: None,
            box_glides: Vec::new(),
            css_size: None,
            moves: Cell::new((None, false)),
            file_prompt: None,
        }
    }

    /// Hold this document's own inline styles to the policy it was built with (S13). The build-time
    /// scrub runs once, before the scripts; [`PageDoc::refuse_if_too_deep`] re-runs it after a script
    /// has changed the tree, so a `style=` attribute or a `<style>` element a script adds is refused
    /// the same way. A page with no policy, or none at all, carries `None`.
    pub fn with_script_policy(mut self, policy: Option<meow_net::ScriptPolicy>) -> Self {
        self.policy = policy;
        self
    }

    /// The policy this page was built with, for a submit that must carry it to the network layer: the
    /// first check is the shell's, every redirect hop's is [`meow_net`]'s.
    pub fn script_policy(&self) -> Option<&meow_net::ScriptPolicy> {
        self.policy.as_ref()
    }

    /// Remember how to make this page's document config again (P2-12).
    pub fn with_config(mut self, config: Box<dyn Fn() -> DocumentConfig>) -> Self {
        self.config = Some(config);
        self
    }

    /// Keep what running this page's scripts later needs, and mark them due (F019 step 2): the
    /// temporary queue a load-time script's navigation lands in, and the node budget the main document
    /// reserved from, so the adjust after the scripts runs where they do. The build's own entry point
    /// into the deferred step; [`PageDoc::run_scripts`] clears both.
    pub(crate) fn with_due_scripts(mut self, queue: LinkNav, budget: MainBudget) -> Self {
        self.scripts_due = true;
        self.nav_queue = Some(queue);
        self.budget = Some(budget);
        self
    }

    /// Hand the load-time script navigations this page queued to the window's own queue. Call once,
    /// right after installing its `LinkNav`: the requests already carry the script marks, so S11/B2
    /// and `location.replace` behave as they do for a post-paint script navigation.
    pub fn deliver_pending_navigation(&mut self, links: &LinkNav) {
        links.requeue(std::mem::take(&mut self.pending_navigation));
    }

    /// The certificate page this document is, when it is one (D81). The shell acts on that page's two
    /// controls only while this document is the one on screen.
    pub fn certificate_page(&self) -> Option<&CertPage> {
        self.certificate.as_ref()
    }

    pub fn set_certificate_page(&mut self, certificate: Option<CertPage>) {
        self.certificate = certificate;
    }

    /// The plain document, dropping the engine (timers and listeners die with it).
    pub fn into_html(self) -> HtmlDocument {
        self.html
    }

    /// Run this document's scripts, if the build left them due (F019 step 2): the engine was prepared
    /// and the policy, base and budgets are this page's own. Their effects land here — the title, the
    /// tree they build — and so do the checks after them: the load-time navigations they queued are
    /// taken into `pending_navigation` (as the build used to take them), the tree is re-measured for
    /// depth, nodes and text, and the main document's unused budget is given back. A tree past a limit
    /// is replaced by the refusal page, with this page's base and the viewport the window gave it, and
    /// the engine is dropped; no queued navigation of a refused page is kept.
    ///
    /// All of them in one call: [`PageDoc::run_script_slice`] with no limit. A second call, and a page
    /// built by hand, do nothing.
    pub fn run_scripts(&mut self) {
        self.run_script_slice(Duration::MAX);
    }

    /// Run the next of this document's due scripts until `slice` has passed (Heavy pages run their
    /// scripts in slices), so a window can paint and take input before the rest: at least one script
    /// runs, in document order, and `DOMContentLoaded` and `load` fire after the last. The tree is
    /// measured again after every slice, as after the whole run, so a slice that took the tree past a
    /// limit is replaced by the refusal page before any paint sees it, and its engine dropped. Answers
    /// whether the page's scripts are now over: then `scripts_due` is cleared, the queued navigations
    /// are taken and the unused budget given back, exactly as [`PageDoc::run_scripts`] does at its end.
    /// A page with nothing due answers `true`.
    pub fn run_script_slice(&mut self, slice: Duration) -> bool {
        if !self.scripts_due {
            return true;
        }
        let (done, errors) = match self.js.as_mut() {
            Some(js) => {
                js.begin_scripts(&mut self.html);
                js.run_script_slice(&mut self.html, slice)
            }
            None => (true, Vec::new()),
        };
        for e in &errors {
            let _ = meow_js::write_line(&mut std::io::stderr(), e);
        }
        // F1: scripts build DOM through natives that do not check depth, so the tree is measured again
        // now they have run, before the next style pass. A page past a limit is replaced and its
        // engine dropped, and its scripts are over.
        if let Some(page) = depth::over_limit(&depth::measure(&self.html)) {
            let config = self
                .config
                .as_ref()
                .map_or_else(DocumentConfig::default, |make| make());
            // P2-12: a refusal must not undo what the window gave this document; it carries the
            // viewport (zoom and window size) over, as `refuse_if_too_deep` does.
            let viewport = self.html.viewport().clone();
            let mut refusal = HtmlDocument::from_html(&page, config);
            refusal.set_viewport(viewport);
            self.html = refusal;
            self.js = None;
            self.scripts_due = false;
            // No queued navigation of a refused page is kept.
            self.nav_queue = None;
            self.give_back_budget();
            return true;
        }
        if !done {
            return false;
        }
        self.scripts_due = false;
        // S11/B2: a load-time script's navigation waited in the temporary queue the build installed;
        // the window's own queue collects it from `pending_navigation` once it is in place.
        self.pending_navigation = self
            .nav_queue
            .take()
            .map(|queue| queue.take())
            .unwrap_or_default();
        self.give_back_budget();
        true
    }

    /// The main document's unused node budget, given back once its scripts are over.
    fn give_back_budget(&mut self) {
        if let Some(budget) = self.budget.take()
            && budget.taken
        {
            crate::adjust_main_budget(&budget.budget, budget.reserved, &self.html);
        }
    }

    /// Whether a build left this page's scripts due, so [`PageDoc::run_scripts`] has not run them yet:
    /// a window that paints first asks this on its next turn (F019), and a page that has run them, or
    /// was built by hand, answers `false`.
    pub fn scripts_due(&self) -> bool {
        self.scripts_due
    }

    /// Start fetching the external scripts this page still owes, off the calling thread, and return at
    /// once: `wake` runs when the last fetch has ended, so a window can stay responsive meanwhile and
    /// run the scripts on its next turn. A page with nothing due, no engine or no external script, or
    /// one already fetching, is left as it is.
    pub fn prefetch_scripts(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        if !self.scripts_due || self.js.as_ref().is_some_and(Js::scripts_running) {
            return;
        }
        if let Some(js) = self.js.as_mut() {
            js.prefetch_scripts(&self.html, wake);
        }
    }

    /// Whether [`PageDoc::run_scripts`] can run now without waiting on the network: nothing is due,
    /// or every fetch [`PageDoc::prefetch_scripts`] started has ended (a page that never started one
    /// fetches in the run itself, as before, and answers `true`).
    pub fn scripts_ready(&self) -> bool {
        !self.scripts_due
            || self
                .js
                .as_ref()
                .is_none_or(|js| js.scripts_running() || js.scripts_fetched())
    }

    /// Play the clicks the page's scripts asked for (`HTMLElement.prototype.click`), in order. The
    /// engine holds the document while a script runs, so `click()` only queues; here each request
    /// becomes the pointer pair a user's click sends, through [`Document::handle_ui_event`]: the
    /// page's listeners run (target, bubbling, cancelable), `preventDefault` stops the activation,
    /// the form snapshot is read after them, and a link or a submit travels the `LinkNav` queue.
    /// The navigation is the script's own, so S11 refuses a download. One batch is played per call: a
    /// click a listener queues waits for the next tick, so a page that clicks in a loop cannot hold
    /// the window thread here (review of ac8b4f6, blocker 2). A `click()` on the element whose own
    /// click is being dispatched is a no-op (the HTML standard's click-in-progress flag, kept by the
    /// engine's `click` native), which ends a handler that clicks itself.
    ///
    /// It runs on the event loop ([`PageDoc::tick`]) and after any event, never inside a script: the
    /// pointer pair is hit-tested, so the document needs a layout before a click can target the node
    /// a load-time script asked for.
    fn drain_clicks(&mut self) {
        if self.clicking {
            return;
        }
        self.clicking = true;
        // One window of one second, so a page that cannot stop clicking itself stops here: the queue
        // is taken as a batch and what is past the budget is dropped (the engine keeps no copy).
        let now = Instant::now();
        if self
            .click_window
            .0
            .is_none_or(|start| now.duration_since(start) >= Duration::from_secs(1))
        {
            self.click_window = (Some(now), 0);
        }
        let (queued, flag) = match &self.js {
            Some(js) => (js.take_clicks(), Some(js.click_flag())),
            None => (Vec::new(), None),
        };
        for id in queued {
            if self.click_window.1 >= MAX_SCRIPT_CLICKS_PER_SECOND {
                break;
            }
            let event = {
                let doc = self.inner();
                doc.get_node(id)
                    .map(|node| node.synthetic_click_event_data(Default::default()))
            };
            let Some(event) = event else { continue };
            // S11: a navigation this click causes was started by the script.
            meow_js::mark_script_navigation();
            if let Some(flag) = &flag {
                flag.set(Some(id));
            }
            self.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
            self.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
            if let Some(flag) = &flag {
                flag.set(None);
            }
            // A click that navigated has had the mark taken by `LinkNav::navigate_to`; one that
            // did not must not mark the next, unrelated navigation as a script's.
            let _ = meow_js::take_script_navigation();
            self.click_window.1 += 1;
        }
        self.clicking = false;
    }

    /// The `form.submit()`/`requestSubmit()`s the page's scripts asked for, played here on the event
    /// loop: each builds the data set and the target a click on its submit control would and queues the
    /// navigation through the same provider a click uses (D223). `submit()` names no submitter and fires
    /// no `submit` event; `requestSubmit()` carries the submitter its prelude event ran for.
    fn drain_form_submits(&mut self) {
        let queued = match &self.js {
            Some(js) => js.take_form_submits(),
            None => Vec::new(),
        };
        for (id, submitter) in queued {
            // S11: a navigation this submit causes was started by the script.
            meow_js::mark_script_navigation();
            if !queue_form_submit(&self.inner(), id, submitter, self.policy.as_ref()) {
                // Nothing navigated, so the mark must not reach the next, unrelated request.
                let _ = meow_js::take_script_navigation();
            }
        }
    }

    /// The `window.scrollTo`/`scrollBy`s the page's scripts asked for, applied here on the event loop
    /// through the same clamped viewport scroll the keys and history restore use. Requests in one tick
    /// coalesce into one move, so a scrolling loop fires one `scroll` event, not one per call; a move
    /// that does not change the offset fires none.
    fn drain_scrolls(&mut self) {
        let boxes = self
            .js
            .as_mut()
            .map(|js| js.take_box_scrolls())
            .unwrap_or_default();
        // One clock for the whole drain: starting a glide samples every running one, and a second
        // sample at the same instant moves nothing, so each box fires at most one `scroll` here.
        let now = Instant::now();
        for request in boxes {
            let id = request.node;
            if request.by {
                let (x, y) = self.box_target(id);
                self.glide_box(id, x + request.x, y + request.y, true, now);
            } else if request.smooth {
                self.glide_box(id, request.x, request.y, true, now);
            } else {
                // The native already moved the box: an instant scroll ends its glide where it landed.
                self.box_glides.retain(|(n, _)| *n != id);
            }
            // An instant move no glide carries on from is heard with its end at once (Scroll events
            // reach the page).
            if request.moved && !self.box_glides.iter().any(|(n, _)| *n == id) {
                self.box_event(id, "scroll");
                self.box_event(id, "scrollend");
            }
        }
        let Some(request) = self.js.as_mut().and_then(|js| js.take_scroll()) else {
            return;
        };
        let smooth = self.js.as_mut().is_some_and(|js| js.take_scroll_smooth());
        // A smooth `By` counts from where a running glide is going, so two of them add up.
        let here = self.inner().viewport_scroll();
        let (from_x, from_y) = if smooth {
            self.glide.as_ref().map_or((here.x, here.y), |glide| {
                (glide.x.target(), glide.y.target())
            })
        } else {
            (here.x, here.y)
        };
        let (target_x, target_y) = match request {
            ScrollRequest::To(x, y) => (x, y),
            ScrollRequest::By(dx, dy) => (from_x + dx, from_y + dy),
        };
        if smooth {
            self.glide_to(target_x, target_y, now);
        } else {
            // An instant move ends any glide where it lands, and ends at once: its `scrollend` follows
            // its `scroll` (Scroll events reach the page).
            self.glide = None;
            if self.scroll_to_xy(target_x, target_y) {
                self.viewport_scroll_ended();
            }
        }
    }

    /// D129: tell this page's engine whether it is the active tab, so a background tab's idle
    /// refill drops to a tenth of the visible rate. No engine (or a refused page) ignores it. A
    /// change runs the page's `visibilitychange` listeners, so it goes through
    /// [`PageDoc::with_js`] like every other entry point; telling a page what it already is runs
    /// nothing.
    pub fn set_visible(&mut self, visible: bool) {
        let Some(js) = &self.js else { return };
        let changed = js.is_visible() != visible;
        js.set_visible(visible);
        if !changed {
            return;
        }
        self.with_js(|page| {
            let Some(js) = &page.js else { return };
            js.enter(&mut page.html, |_| js.visibility_changed());
        });
    }

    /// The work every path that ran page JavaScript owes the shell before its next style pass: play
    /// the clicks a listener asked for — each runs the page again through [`PageDoc::drive`] — and
    /// re-measure the tree, which may now be past a cap. Only [`PageDoc::with_js`] calls it.
    fn after_js(&mut self) {
        self.drain_clicks();
        self.refuse_if_too_deep();
    }

    /// Run page JavaScript for one entry point, then [`PageDoc::after_js`]: the only way an entry
    /// point touches the engine. `drive` runs events and clicks, `tick` timers and settles fetches,
    /// `scrolled` the scroll events, so no path that runs the page can skip the checks after it.
    /// `unload` is the one exception and says why at the method.
    fn with_js<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let out = f(self);
        self.after_js();
        out
    }

    /// Settle the page's `fetch()`es, then run the timers due at `now`; true when anything ran (the page
    /// may have changed, so the caller redraws). D47: the resolution and the microtasks it queued happen
    /// here, on the event loop.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.js.is_none() {
            return false;
        }
        self.with_js(|page| {
            // `scrollY`/`pageYOffset` read the offset as of the start of this call into JS.
            let Some(js) = &page.js else { return false };
            js.set_scroll_y(page.inner().viewport_scroll().y);
            // A window resize or a zoom since the last tick is one `resize`, however many steps it
            // took: the page lays out once for the size it now has, before this tick's timers.
            let size = css_size(&page.inner());
            let resized = page.css_size.is_some_and(|seen| seen != size);
            page.css_size = Some(size);
            if resized {
                js.enter(&mut page.html, |_| js.resized());
            }
            let (settled, ran) = js.enter(&mut page.html, |_| (js.poll_fetches(), js.tick(now)));
            // A script's `form.submit()` is played here on the event loop, as a click would be: the
            // data set and the navigation are built here, not while the engine held the document.
            page.drain_form_submits();
            // A script's `window.scrollTo`/`scrollBy` moves the viewport here, clamped, so the `scroll`
            // event fires from the shell and a no-op move fires nothing.
            page.drain_scrolls();
            resized || settled > 0 || ran > 0
        })
    }

    /// Say goodbye to a document that is about to be replaced or dropped (D220): its `beforeunload`
    /// listeners run, then its `unload` listeners, once each, on the document and the window — a page's
    /// last chance to save a draft, clear a lock or send the last beacon. A handler's returned string
    /// prompts nothing (this build draws no dialog) and a throwing handler is logged without stopping
    /// the rest or the navigation. Bounded by the page budget like any other script: a page that has
    /// spent it has no time left to run a handler.
    pub fn unload(&mut self) {
        crate::interact::forget_chosen_files(self.inner().id());
        let Some(js) = &self.js else { return };
        // Not through `with_js`: the document is being replaced or dropped, so it plays no queued
        // click (that would only navigate a dying page) and skips the depth re-measure — whatever a
        // goodbye handler built goes away with the document, and the refusal page exists to keep
        // style and layout off a tree that lives on.
        js.enter(&mut self.html, |_| {
            js.lifecycle("beforeunload");
            js.lifecycle("unload");
        });
    }

    /// F1: a timer, a settled `fetch()` or an event handler may have built a tree deeper than style and
    /// layout can recurse over. Measured (iteratively) before the next style pass; past a limit the document
    /// is replaced by the refusal page and the engine dropped, so nothing keeps building. P2-8: only when a
    /// native may have changed the tree since the last measure; a pointer move on a page near `MAX_NODES`
    /// used to walk every node. A page with no engine is still measured: the depth guard is callable on a
    /// hand-built document (P2-12).
    pub fn refuse_if_too_deep(&mut self) {
        let changed = if let Some(js) = &self.js {
            let changes = js.tree_changes();
            if self.measured == Some(changes) {
                return;
            }
            self.measured = Some(changes);
            true
        } else {
            false
        };
        // S13: a script can add a `style=` attribute or a `<style>` element after the build-time scrub;
        // hold those to the same policy before the next style pass. Gated on the change signal above,
        // so an idle page never walks its tree here, and the scrub can only remove nodes and attributes
        // (it cannot deepen the tree the measure below is about).
        if changed && let Some(policy) = self.policy.as_ref() {
            crate::refuse_inline_styles(&mut self.html, policy);
        }
        if let Some(page) = depth::over_limit(&depth::measure(&self.html)) {
            let config = self
                .config
                .as_ref()
                .map_or_else(DocumentConfig::default, |make| make());
            // The new document starts with the default viewport; the shell sets zoom and colour scheme only
            // on a document swap, so what the window gave this one is carried over (P2-12).
            let viewport = self.html.viewport().clone();
            let mut refusal = HtmlDocument::from_html(&page, config);
            refusal.set_viewport(viewport);
            self.html = refusal;
            self.js = None;
        }
    }

    /// Enter, or Space, on the focused element (P2-7). The click goes through [`Document::handle_ui_event`] like
    /// a mouse click, so the page's listeners run first and may `preventDefault`, the form is read after
    /// they have, and a link's navigation arrives through the `LinkNav` queue as a mouse click's does —
    /// script or no script, so the load never runs on the window thread. A toggle the activation flips
    /// fires `change` as a browser's activation does, through the same record a pointer click leaves.
    pub fn activate(&mut self, space: bool) -> Activation {
        let (event, toggle, blank) = match plan_activation(&self.inner(), space) {
            // Alpha item 3: a `target=_blank` link is the page's click first. Blitz queues the
            // navigation when no listener prevented the click, and the mark makes that navigation
            // the background-tab one.
            Planned::NewTab(_, event) => (event, false, true),
            Planned::Link(_, event) => (event, false, false),
            Planned::Click(id, event) => {
                let toggle = self.js.is_some() && toggles(&self.inner(), id, space);
                (event, toggle, false)
            }
            Planned::Nothing => return Activation::None,
        };
        let click = || {
            self.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
            self.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
        };
        if blank {
            blank_click(click);
        } else {
            click();
        }
        if toggle {
            // The handler turns the toggle's `input` into `change` as it is delivered; whatever
            // the activation left queued is delivered here.
            self.poll(None);
        }
        Activation::Clicked
    }

    /// A pointer press on a `target=_blank` link: the page's click first, the same pointer pair
    /// [`activate`](Self::activate) sends for Enter. Its listeners run and may `preventDefault`;
    /// only a click none prevented queues the background tab, through the navigation Blitz's own
    /// default action asks for. False when the pointer is not on such a link, so the caller opens it
    /// the Ctrl-click way itself.
    pub fn blank_link_click(&mut self) -> bool {
        let Some(id) = self.inner().get_hover_node_id() else {
            return false;
        };
        if new_tab_link_at(&self.inner(), id).is_none() {
            return false;
        }
        let Some(event) = self
            .inner()
            .get_node(id)
            .map(|node| node.synthetic_click_event_data(Default::default()))
        else {
            return false;
        };
        blank_click(|| {
            self.handle_ui_event(UiEvent::untimed(UiEventData::PointerDown(event.clone())));
            self.handle_ui_event(UiEvent::untimed(UiEventData::PointerUp(event)));
        });
        true
    }

    /// The `scroll` event a browser fires at the document and window once the viewport moved; false
    /// and no event when it did not (the key was pressed at the top or the bottom).
    fn scrolled(&mut self, before: (f64, f64)) -> bool {
        let at = self.inner().viewport_scroll();
        if (at.x, at.y) == before {
            return false;
        }
        self.fire_scroll(at.y);
        true
    }

    /// Report a viewport move the shell's own scroll did not make: a wheel, which blitz-dom applies
    /// as it handles the event, or a fling it animates between frames. One `scroll` event when the
    /// offset differs from the one last reported; false and no event when it does not.
    pub fn report_scroll(&mut self) -> bool {
        let at = self.inner().viewport_scroll();
        if (at.x, at.y) == self.scroll_reported {
            return false;
        }
        self.fire_scroll(at.y);
        true
    }

    fn fire_scroll(&mut self, y: f64) {
        let at = self.inner().viewport_scroll();
        self.scroll_reported = (at.x, at.y);
        self.with_js(|page| {
            if let Some(js) = &page.js {
                // The natives write through the shared document, which `enter` swaps in; outside it they
                // see the empty placeholder (a handler's `getElementById` would return null).
                js.enter(&mut page.html, |_| js.scrolled(y));
            }
        });
    }

    /// Scroll the viewport by `step`; false when the offset did not move (already at the top or the
    /// bottom), so the caller can repaint without a no-op. The state helper `scroll_to` is the same
    /// for an absolute offset below.
    pub fn scroll(&mut self, step: Scroll, viewport_h: f64) -> bool {
        let here = self.inner().viewport_scroll();
        {
            let mut doc = self.inner_mut();
            apply_scroll(&mut doc, step, viewport_h);
        }
        self.scrolled((here.x, here.y))
    }

    /// Glide the viewport by `step` from where it is, or from where a running glide is going, so a
    /// held key keeps moving: the key path (Smooth scrolling is the shell's). The first frame of the
    /// glide is applied at once; false when the step moves nothing.
    pub fn scroll_smooth(&mut self, step: Scroll, viewport_h: f64, now: Instant) -> bool {
        // Focus inside a scroll container sends the step to the innermost one that can still move
        // that way (Box scrolls glide); the viewport takes it only when none can.
        if let Some(id) = self.box_for_step(step) {
            let (x, from) = self.box_target(id);
            let page = self
                .inner()
                .get_node(id)
                .map_or(0.0, |n| f64::from(n.client_height()));
            let target = match step {
                Scroll::Lines(n) => from + f64::from(n) * crate::interact::LINE_PX,
                Scroll::Pages(n) => from + f64::from(n) * page * 0.9,
                Scroll::Top => 0.0,
                Scroll::Bottom => f64::MAX,
            };
            return self.glide_box(id, x, target, false, now);
        }
        let here = self.inner().viewport_scroll();
        let (from_x, from_y) = self.glide.as_ref().map_or((here.x, here.y), |glide| {
            (glide.x.target(), glide.y.target())
        });
        let target = match step {
            Scroll::Lines(n) => from_y + f64::from(n) * crate::interact::LINE_PX,
            Scroll::Pages(n) => from_y + f64::from(n) * viewport_h * 0.9,
            Scroll::Top => 0.0,
            Scroll::Bottom => f64::MAX,
        };
        self.glide_to(from_x, target, now)
    }

    /// Start a glide to `(x, y)`, or send the running one there from where it stands, and take its
    /// first sample at `now`. The target is held to the scroll range first, so a glide toward the end
    /// of the page ends there and not at a coordinate past it. Both axes run on one clock, as a box's
    /// glide does.
    pub fn glide_to(&mut self, x: f64, y: f64, now: Instant) -> bool {
        let (max_x, max_y) = self.max_scroll();
        let (to_x, to_y) = (x.clamp(0.0, max_x), y.clamp(0.0, max_y));
        let here = self.inner().viewport_scroll();
        // Nothing to glide to (a key at the end it points past): no glide, so no `scrollend` either.
        if self.glide.is_none() && to_x == here.x && to_y == here.y {
            return false;
        }
        match &mut self.glide {
            Some(glide) => {
                glide.x.retarget(here.x, to_x, now);
                glide.y.retarget(here.y, to_y, now);
            }
            None => {
                self.glide = Some(Glide {
                    x: ScrollAnimator::new(here.x, to_x, now),
                    y: ScrollAnimator::new(here.y, to_y, now),
                })
            }
        }
        self.advance_scroll(now)
    }

    /// Take the running glide's sample for `now`: the viewport moves there (one `scroll` event when
    /// it moved), and the glide that reached its end is dropped with one `scrollend`. False when no
    /// glide runs or this sample moved nothing.
    pub fn advance_scroll(&mut self, now: Instant) -> bool {
        let boxes = self.advance_boxes(now);
        let Some(glide) = self.glide.clone() else {
            return boxes;
        };
        let (max_x, max_y) = self.max_scroll();
        let x = glide.x.offset_at(now, max_x);
        let y = glide.y.offset_at(now, max_y);
        let ended = glide.x.done(now) && glide.y.done(now);
        let moved = self.scroll_to_xy(x, y);
        if ended {
            self.glide = None;
            self.with_js(|page| {
                if let Some(js) = &page.js {
                    js.enter(&mut page.html, |_| js.scroll_ended());
                }
            });
        }
        moved || boxes
    }

    /// Take every running box glide's sample for `now` (Box scrolls glide): each box moves there, a
    /// glide that reached its end is dropped, and so is one whose box left the document. True when a
    /// box moved.
    fn advance_boxes(&mut self, now: Instant) -> bool {
        if self.box_glides.is_empty() {
            return false;
        }
        let glides = std::mem::take(&mut self.box_glides);
        let mut moved = false;
        // The page hears one `scroll` at each box a sample moved and one `scrollend` at each box whose
        // glide ended, after the samples (Scroll events reach the page).
        let mut events = Vec::new();
        let mut keep = Vec::with_capacity(glides.len());
        {
            let mut doc = self.inner_mut();
            for (id, glide) in glides {
                let before = match doc.get_node(id) {
                    Some(n) if n.flags.is_in_document() => *n.scroll_offset(),
                    _ => continue,
                };
                let (_, max) = doc.node_scroll_bounds(id, true);
                let x = glide.x.offset_at(now, max.x);
                let y = glide.y.offset_at(now, max.y);
                doc.scroll_to(id, x, y, blitz_dom::ScrollBehavior::Instant);
                let this = doc
                    .get_node(id)
                    .is_some_and(|n| *n.scroll_offset() != before);
                moved |= this;
                if this {
                    events.push((id, "scroll"));
                }
                if glide.x.done(now) && glide.y.done(now) {
                    events.push((id, "scrollend"));
                } else {
                    keep.push((id, glide));
                }
            }
            if moved {
                doc.shell_provider.request_redraw();
            }
        }
        // A box glide started while this one ran (none can, but the order is kept) goes after.
        keep.append(&mut self.box_glides);
        self.box_glides = keep;
        for (id, ty) in events {
            self.box_event(id, ty);
        }
        moved
    }

    /// One `scroll` or `scrollend` at element `id`, which does not bubble (Scroll events reach the page);
    /// none at one a listener has since taken out of the document.
    fn box_event(&mut self, id: NodeId, ty: &str) {
        let live = |n: &blitz_dom::Node| n.flags.is_in_document();
        if !self.inner().get_node(id).is_some_and(live) {
            return;
        }
        self.with_js(|page| {
            if let Some(js) = &page.js {
                js.enter(&mut page.html, |_| {
                    js.dispatch(ty, false, &[id], &[]);
                });
            }
        });
    }

    /// One `scrollend` at the document and window, for a viewport move that ended as it happened.
    fn viewport_scroll_ended(&mut self) {
        self.with_js(|page| {
            if let Some(js) = &page.js {
                js.enter(&mut page.html, |_| js.scroll_ended());
            }
        });
    }

    /// Glide element `id`'s own box to `(x, y)`, or send its running glide there from where the box
    /// stands, and take the first sample at `now` (Box scrolls glide). The target is held to what the
    /// box can scroll, `overflow: hidden` included only for a script's scroll. False when there is
    /// nothing to glide or the first sample moved nothing.
    pub fn glide_box(&mut self, id: NodeId, x: f64, y: f64, script: bool, now: Instant) -> bool {
        let (here, max) = {
            let doc = self.inner();
            let Some(node) = doc.get_node(id).filter(|n| n.flags.is_in_document()) else {
                return false;
            };
            (*node.scroll_offset(), doc.node_scroll_bounds(id, script).1)
        };
        let to_x = x.clamp(0.0, max.x.max(0.0));
        let to_y = y.clamp(0.0, max.y.max(0.0));
        match self.box_glides.iter_mut().find(|(n, _)| *n == id) {
            Some((_, glide)) => {
                glide.x.retarget(here.x, to_x, now);
                glide.y.retarget(here.y, to_y, now);
            }
            None if to_x == here.x && to_y == here.y => return false,
            None => self.box_glides.push((
                id,
                Glide {
                    x: ScrollAnimator::new(here.x, to_x, now),
                    y: ScrollAnimator::new(here.y, to_y, now),
                },
            )),
        }
        self.advance_scroll(now)
    }

    /// Where box `id`'s running glide is going, or where the box stands when none runs.
    fn box_target(&self, id: NodeId) -> (f64, f64) {
        match self.box_glides.iter().find(|(n, _)| *n == id) {
            Some((_, glide)) => (glide.x.target(), glide.y.target()),
            None => self
                .inner()
                .get_node(id)
                .map_or((0.0, 0.0), |n| (n.scroll_offset().x, n.scroll_offset().y)),
        }
    }

    /// The innermost scroll container around the focused element that can still move the way `step`
    /// points, counted from where a running glide is going (Box scrolls glide); `None` sends the step
    /// to the viewport.
    fn box_for_step(&self, step: Scroll) -> Option<NodeId> {
        let down = match step {
            Scroll::Lines(n) | Scroll::Pages(n) => n > 0,
            Scroll::Top => false,
            Scroll::Bottom => true,
        };
        let doc = self.inner();
        let root = doc.try_root_element().map(|r| r.id);
        let mut at = doc.get_focussed_node_id();
        while let Some(id) = at {
            if Some(id) == root {
                return None;
            }
            let node = doc.get_node(id)?;
            let (_, max) = doc.node_scroll_bounds(id, false);
            if max.y > 0.0 {
                let y = match self.box_glides.iter().find(|(n, _)| *n == id) {
                    Some((_, glide)) => glide.y.target(),
                    None => node.scroll_offset().y,
                };
                if (down && y < max.y) || (!down && y > 0.0) {
                    return Some(id);
                }
            }
            at = node.parent;
        }
        None
    }

    /// The scroll offsets of the scroll containers from `node` up to the root, innermost first: what a
    /// wheel turn there can move (Box scrolls glide).
    fn box_offsets_from(&self, node: Option<NodeId>) -> Vec<(NodeId, (f64, f64))> {
        let doc = self.inner();
        let root = doc.try_root_element().map(|r| r.id);
        let mut found = Vec::new();
        let mut at = node;
        while let Some(id) = at {
            if Some(id) == root {
                break;
            }
            let Some(n) = doc.get_node(id) else { break };
            if n.is_scroll_container() {
                found.push((id, (n.scroll_offset().x, n.scroll_offset().y)));
            }
            at = n.parent;
        }
        found
    }

    /// Put a jump another path already made (`before` to `after`, both axes) back where it started,
    /// and glide it instead: a fragment navigation, which blitz-dom applies at once. Nothing has heard
    /// the jump yet, so the page hears only the glide's own events.
    pub fn glide_from(&mut self, before: (f64, f64), after: (f64, f64), now: Instant) -> bool {
        {
            let mut doc = self.inner_mut();
            scroll_to_xy(&mut doc, before.0, before.1);
        }
        self.glide_to(after.0, after.1, now)
    }

    /// A same-document fragment navigation the window routes here (`interact::scroll_to_fragment`): a
    /// script's `location.hash`, or the page's own address with another fragment, glided rather than
    /// jumped; `false` for a URL that is not one, which then loads as usual.
    pub fn glide_to_fragment(&mut self, url: &url::Url, marked: bool, now: Instant) -> bool {
        let before = self.inner().viewport_scroll();
        let done = {
            let mut doc = self.inner_mut();
            crate::interact::scroll_to_fragment(&mut doc, url, marked)
        };
        if done {
            let after = self.inner().viewport_scroll();
            if (after.x, after.y) != (before.x, before.y) {
                self.glide_from((before.x, before.y), (after.x, after.y), now);
            }
        }
        done
    }

    /// Turn a line wheel's jumps into glides (Box scrolls glide): each box in `boxes` and the viewport
    /// that blitz-dom moved goes back where it stood, and glides the same distance from where a running
    /// glide of its own is going, so notches in a row add up.
    fn glide_wheel(&mut self, before: (f64, f64), boxes: &[(NodeId, (f64, f64))]) {
        let now = Instant::now();
        for &(id, (bx, by)) in boxes {
            let (ax, ay) = self
                .inner()
                .get_node(id)
                .map_or((bx, by), |n| (n.scroll_offset().x, n.scroll_offset().y));
            if (ax, ay) == (bx, by) {
                continue;
            }
            let (tx, ty) = self.box_target(id);
            self.inner_mut()
                .scroll_to(id, bx, by, blitz_dom::ScrollBehavior::Instant);
            self.glide_box(id, tx + (ax - bx), ty + (ay - by), false, now);
        }
        let after = self.inner().viewport_scroll();
        if (after.x, after.y) != before {
            let (from_x, from_y) = self
                .glide
                .as_ref()
                .map_or(before, |glide| (glide.x.target(), glide.y.target()));
            self.glide_from(
                before,
                (from_x + (after.x - before.0), from_y + (after.y - before.1)),
                now,
            );
        }
    }

    /// When the loop should take the running glide's next sample; `None` when no glide runs, so an
    /// idle page asks for no frames. Every animator's frame is asked for, so an axis that ends first
    /// cannot hold the other back.
    pub fn next_scroll_frame(&self, now: Instant) -> Option<Instant> {
        self.glide
            .iter()
            .flat_map(|glide| [&glide.x, &glide.y])
            .chain(
                self.box_glides
                    .iter()
                    .flat_map(|(_, glide)| [&glide.x, &glide.y]),
            )
            .map(|glide| glide.next_frame(now))
            .min()
    }

    /// The largest `(x, y)` offset the viewport can take: Blitz's own clamp, asked by a move to the
    /// end of each axis and back, so the answers are the ones every scroll here is held to.
    fn max_scroll(&mut self) -> (f64, f64) {
        let mut doc = self.inner_mut();
        let here = doc.viewport_scroll();
        doc.scroll_viewport_by(-meow_js::MAX_SCROLL_OFFSET, 0.0);
        let max_x = doc.viewport_scroll().x;
        doc.scroll_viewport_by(max_x - here.x, 0.0);
        doc.scroll_viewport_by(0.0, -meow_js::MAX_SCROLL_OFFSET);
        let max_y = doc.viewport_scroll().y;
        doc.scroll_viewport_by(0.0, max_y - here.y);
        (max_x, max_y)
    }

    /// Scroll the viewport so its top-left corner sits at `(x, y)`; false when the offset did not move.
    pub fn scroll_to_xy(&mut self, x: f64, y: f64) -> bool {
        let here = self.inner().viewport_scroll();
        {
            let mut doc = self.inner_mut();
            scroll_to_xy(&mut doc, x, y);
        }
        self.scrolled((here.x, here.y))
    }

    /// Scroll the viewport so its top sits at `offset`, keeping the sideways offset where it stands;
    /// false when the offset did not move.
    pub fn scroll_to(&mut self, offset: f64) -> bool {
        let x = self.inner().viewport_scroll().x;
        self.scroll_to_xy(x, offset)
    }

    /// When the event loop should next wake: the next timer, a [`FETCH_POLL`] from now while a
    /// `fetch()` is in flight (the request runs on its own thread and cannot wake the loop itself yet),
    /// queued work for the next tick, or a `storage` listener's next poll. The earliest wins.
    pub fn next_timer(&self) -> Option<Instant> {
        let js = self.js.as_ref()?;
        let fetch = js
            .has_pending_fetches()
            .then(|| Instant::now() + FETCH_POLL);
        // `drain_clicks` plays one batch per tick, so a click a listener queued is a deadline of its
        // own: the loop must wake to play it even when nothing else is due (review of ac8b4f6).
        let click = js.has_pending_clicks().then(Instant::now);
        // A queued `form.submit()` is the same: it is played on the next tick.
        let submit = js.has_pending_form_submits().then(Instant::now);
        // A queued `scrollTo`/`scrollBy` too: it is applied on the next tick.
        let scroll = js.has_pending_scroll().then(Instant::now);
        // A page listening for `storage` events polls for other tabs' writes on its own schedule.
        let storage = js.next_storage_poll();
        // A write the flush throttle held back lands a second after the last one.
        let flush = js.next_storage_flush();
        [js.next_due(), fetch, click, submit, scroll, storage, flush]
            .into_iter()
            .flatten()
            .min()
    }

    /// Errors logged by listeners and timers since the last call.
    pub fn take_js_errors(&self) -> Vec<String> {
        self.js.as_ref().map(Js::take_errors).unwrap_or_default()
    }

    fn drive(&mut self, f: impl FnOnce(&mut EventDriver<'_, JsHandler<'_>>)) {
        if self.js.is_none() {
            return;
        }
        self.with_js(|page| {
            let Some(js) = &page.js else { return };
            // A listener reads `scrollY` as of the moment it starts, like any other script.
            js.set_scroll_y(page.inner().viewport_scroll().y);
            let policy = page.policy.clone();
            let moves = &page.moves;
            js.enter(&mut page.html, |shared| {
                let mut doc = shared.clone();
                let mut driver = EventDriver::new(&mut doc, JsHandler { js, policy, moves });
                f(&mut driver);
            });
        });
    }
}

/// Say goodbye to the document a window is showing before the shell replaces or drops it:
/// [`PageDoc::unload`] when it is one of ours, and nothing for any other `Document`.
pub fn unload_document(doc: &mut dyn Document) {
    if let Some(page) = (doc as &mut dyn std::any::Any).downcast_mut::<PageDoc>() {
        page.unload();
    }
}

impl Deref for PageDoc {
    type Target = HtmlDocument;
    fn deref(&self) -> &HtmlDocument {
        &self.html
    }
}

impl DerefMut for PageDoc {
    fn deref_mut(&mut self) -> &mut HtmlDocument {
        &mut self.html
    }
}

/// A scroll container's running glide (Box scrolls glide): one animator per axis on one clock. The
/// viewport's glide is the same pair, so x and y are sampled and retargeted together.
#[derive(Debug, Clone)]
struct Glide {
    x: ScrollAnimator,
    y: ScrollAnimator,
}

impl Document for PageDoc {
    fn inner(&self) -> DocGuard<'_> {
        self.html.inner()
    }

    fn inner_mut(&mut self) -> DocGuardMut<'_> {
        self.html.inner_mut()
    }

    fn handle_ui_event(&mut self, event: UiEvent) {
        // A click the user made, not one a script's `click()` plays (`drain_clicks` sets `clicking`):
        // only that one may open a file input's picker (A file input asks the user for its files).
        let user_click = matches!(&event.data, UiEventData::PointerUp(_)) && !self.clicking;
        CLICK_THROUGH.with(|slot| slot.set(None));
        let before = self.inner().viewport_scroll();
        self.inner_mut().take_fragment_click();
        self.handle_ui_event_inner(event);
        // Clicked fragment links glide: Blitz jumped to the link's target while it handled the
        // click (Enter on a focused link is the same click), and the jump becomes a glide from here.
        if self.inner_mut().take_fragment_click() {
            let after = self.inner().viewport_scroll();
            if (after.x, after.y) != (before.x, before.y) {
                self.glide_from((before.x, before.y), (after.x, after.y), Instant::now());
            }
        }
        if user_click {
            let target = if self.js.is_some() {
                CLICK_THROUGH.with(Cell::take)
            } else {
                self.inner().get_hover_node_id()
            };
            if let Some(input) = target.and_then(|id| file_input_for_click(&self.inner(), id)) {
                self.pick_files(input);
            }
        }
    }

    fn poll(&mut self, task_context: Option<std::task::Context<'_>>) -> bool {
        // Events queued by the document itself (focus, input) still reach the page's listeners.
        if self.js.is_some() && self.html.has_pending_events() {
            self.drive(|d| d.flush_pending_events());
        }
        self.html.poll(task_context)
    }
}

impl PageDoc {
    fn handle_ui_event_inner(&mut self, event: UiEvent) {
        // D70: two events can submit a form, and the form's data set has to be read before either
        // reaches Blitz: the click, which blitz-dom dispatches on PointerUp (the PointerDown before
        // it has already put the pointer's node in hover, and a synthetic click sends both), and
        // Enter in a field, which submits the form the focused field belongs to.
        let (submitter, click) = match &event.data {
            UiEventData::PointerUp(e) => (
                self.inner().get_hover_node_id(),
                Some((e.coords.page_x, e.coords.page_y)),
            ),
            UiEventData::KeyDown(key) if key.key.to_string() == "Enter" => {
                (self.inner().get_focussed_node_id(), None)
            }
            _ => (None, None),
        };
        match submitter {
            Some(id) => snapshot_form(&self.inner(), id, click),
            None => clear_form_snapshot(),
        }
        let enter = matches!(&event.data, UiEventData::KeyDown(_));
        if let UiEventData::Wheel(wheel) = &event.data {
            // A wheel turned in lines (a mouse's notches) glides (Box scrolls glide); one in pixels (a
            // trackpad) already moves smoothly and stays immediate. blitz-dom scrolls for the wheel as
            // it handles it, after the page's cancelable `wheel`, so a line turn's jump is put back
            // and glided before anything hears it.
            let lines = matches!(wheel.delta, BlitzWheelDelta::Lines(..));
            let at = self.inner().viewport_scroll();
            let before = (at.x, at.y);
            let hovered = self.inner().get_hover_node_id();
            let boxes = self.box_offsets_from(hovered);
            // blitz-dom scrolls for a wheel as it handles it; the page hears the move as a `scroll`.
            if self.js.is_some() {
                self.drive(|d| d.handle_ui_event(event));
            } else {
                let mut doc = self.inner_mut();
                EventDriver::new(&mut *doc, ClickGuard { looping: false }).handle_ui_event(event);
            }
            if lines {
                self.glide_wheel(before, &boxes);
                self.report_scroll();
            } else {
                // A pixel wheel moves at once: each box and the viewport it moved hear a `scroll` and,
                // since this move is whole, a `scrollend` (Scroll events reach the page).
                for (id, was) in boxes {
                    let now = self
                        .inner()
                        .get_node(id)
                        .map_or(was, |n| (n.scroll_offset().x, n.scroll_offset().y));
                    if now != was {
                        self.box_event(id, "scroll");
                        self.box_event(id, "scrollend");
                    }
                }
                if self.report_scroll() {
                    self.viewport_scroll_ended();
                }
            }
            return;
        }
        if self.js.is_some() {
            self.drive(|d| d.handle_ui_event(event));
        } else {
            // A page with no script still holds its form submits to `form-action`: the click's
            // submitter is the hovered node (a child of the button included) and Enter's is the
            // focused text field, so every action is checked before anything is queued.
            let refused = match submitter {
                Some(id) if enter => enter_submit_action(&self.inner(), id).is_some_and(|action| {
                    !form_action_allowed(&self.inner(), self.policy.as_ref(), &action)
                }),
                Some(id) => click_submit_actions(&self.inner(), id)
                    .iter()
                    .any(|action| {
                        !form_action_allowed(&self.inner(), self.policy.as_ref(), action)
                    }),
                None => false,
            };
            if refused {
                return;
            }
            // Enter's default action is the implicit submission, which is the shell's: Blitz's own
            // counts a form's text fields its own way (a control with no `type` not at all, a submit
            // button ignored), so a blocked Enter sends nothing and a submitted one is queued here —
            // Blitz must not also submit it.
            if enter
                && let Some(id) = submitter
                && let Some(form) = enter_form(&self.inner(), id)
            {
                if !implicit_submission_blocked(&self.inner(), form) {
                    queue_enter_submit(&self.inner(), id, self.policy.as_ref());
                }
                return;
            }
            // A click can send Blitz's default-action walk from a `<label>` into the input it is
            // bound to and back: the walk has no guard, and the call stack overflows. The shell
            // holds that one default action back and submits for it below.
            let looping = matches!(&event.data, UiEventData::PointerUp(_))
                && submitter.is_some_and(|id| recursive_label(&self.inner(), id));
            {
                let mut doc = self.inner_mut();
                let mut driver = EventDriver::new(&mut *doc, ClickGuard { looping });
                driver.handle_ui_event(event);
            }
            // A form with a `file:` action is dropped by Blitz, and Blitz's click handler has no
            // branch for an `<input type=image>`; without scripts this is the only place either can
            // be submitted.
            if let Some(id) = submitter {
                queue_file_form(&self.inner(), id, enter, click);
                if !enter {
                    submit_image(&self.inner(), id);
                    if looping {
                        submit_click_default(&self.inner(), id);
                    }
                }
            }
        }
    }

    /// The default action of a user's click on a file input: ask the chooser for files. Chosen files
    /// replace the input's; a cancel keeps them; with no chooser the window is asked to prompt for a
    /// path ([`PageDoc::take_file_prompt`]).
    fn pick_files(&mut self, input: NodeId) {
        let Some(request) = pick_request(&self.inner(), input) else {
            return;
        };
        let shell = self.inner().shell_provider.clone();
        match file_picker::choose(&*shell, &request) {
            Picked::Files(paths) => {
                if let Some(files) = file_picker::usable(&paths, request.multiple) {
                    self.attach(input, files);
                }
            }
            Picked::Cancelled => {}
            Picked::NoPicker => {
                self.file_prompt = Some(FilePrompt {
                    input,
                    multiple: request.multiple,
                });
            }
        }
    }

    /// The file input waiting for a path typed in the address field, once: the window opens the
    /// prompt and the next call answers `None`.
    pub fn take_file_prompt(&mut self) -> Option<FilePrompt> {
        self.file_prompt.take()
    }

    /// Give the file input `input` the files at `paths`, typed in the address field when no chooser
    /// could answer: the same rules as a chooser's answer (regular files only, one without
    /// `multiple`, within the caps). False, leaving the input as it was, when none can be used or the
    /// node is no longer a file input.
    pub fn attach_files(&mut self, input: NodeId, paths: &[PathBuf]) -> bool {
        let Some(request) = pick_request(&self.inner(), input) else {
            return false;
        };
        let Some(files) = file_picker::usable(paths, request.multiple) else {
            return false;
        };
        self.attach(input, files);
        true
    }

    /// Keep `files` as what `input` sends, show the page the first one's name behind `C:\fakepath\`
    /// as the input's `value`, and fire `input` and `change` at it, as a browser does once the user
    /// has chosen.
    fn attach(&mut self, input: NodeId, files: Vec<PathBuf>) {
        let doc_id = self.inner().id();
        let shown = files.first().map(|first| file_picker::fake_path(first));
        crate::interact::set_chosen_files(doc_id, input, files);
        if let Some(shown) = shown {
            let mut doc = self.inner_mut();
            doc.mutate().set_attribute(
                input,
                QualName::new(None, ns!(), LocalName::from("value")),
                &shown,
            );
        }
        if self.js.is_none() {
            return;
        }
        let chain: Vec<NodeId> = {
            let doc = self.inner();
            // Elements only: `dispatch` adds the document and the window itself for a bubbling event.
            std::iter::once(input)
                .chain(AncestorTraverser::new(&doc, input))
                .filter(|id| doc.get_node(*id).is_some_and(|node| node.is_element()))
                .collect()
        };
        self.with_js(|page| {
            let Some(js) = &page.js else { return };
            js.enter(&mut page.html, |_| {
                js.dispatch("input", true, &chain, &[]);
                js.dispatch("change", true, &chain, &[]);
            });
        });
    }
}

/// The file input a click on `target` opens the picker of: `target` or the first ancestor that is
/// an enabled `<input type=file>`, or the file input a `<label>` on that walk is bound to. The walk
/// stops at the first input or label it meets, so a click inside another control opens nothing.
fn file_input_for_click(doc: &BaseDocument, target: NodeId) -> Option<NodeId> {
    for id in std::iter::once(target).chain(AncestorTraverser::new(doc, target)) {
        let element = doc.get_node(id)?.element_data()?;
        match &*element.name.local {
            "input" => return is_file_input(doc, id).then_some(id),
            "label" => {
                let bound = doc.label_bound_input_element(id)?.id;
                return is_file_input(doc, bound).then_some(bound);
            }
            _ => {}
        }
    }
    None
}

/// Whether `id` is an `<input type=file>` that is not disabled.
fn is_file_input(doc: &BaseDocument, id: NodeId) -> bool {
    doc.get_node(id)
        .and_then(|node| node.element_data())
        .is_some_and(|element| {
            &*element.name.local == "input"
                && element
                    .attr(LocalName::from("type"))
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("file"))
                && element.attr(LocalName::from("disabled")).is_none()
        })
}

/// What a file input asks the chooser for: its `multiple`, and the extensions its `accept` names.
/// `None` when `input` is not an enabled file input.
fn pick_request(doc: &BaseDocument, input: NodeId) -> Option<PickRequest> {
    if !is_file_input(doc, input) {
        return None;
    }
    let element = doc.get_node(input)?.element_data()?;
    Some(PickRequest {
        multiple: element.attr(LocalName::from("multiple")).is_some(),
        extensions: file_picker::accept_extensions(
            element.attr(LocalName::from("accept")).unwrap_or_default(),
        ),
    })
}

struct JsHandler<'a> {
    js: &'a Js,
    /// The policy this page was built with (S13): a click or Enter whose submit the policy refuses
    /// sends nothing, so its default action is prevented before Blitz queues the request.
    policy: Option<meow_net::ScriptPolicy>,
    /// The page's pointer-move clock ([`PageDoc`]'s `moves`).
    moves: &'a Cell<(Option<Timestamp>, bool)>,
}

/// Holds back the one default action [`recursive_label`] names, on a page with no script: Blitz still
/// dispatches the pointer event and its click, only the click's default action is skipped.
struct ClickGuard {
    looping: bool,
}

impl EventHandler for ClickGuard {
    fn handle_event(
        &mut self,
        _chain: &[NodeId],
        event: &mut DomEvent,
        _doc: &mut dyn Document,
        state: &mut EventState,
    ) {
        if self.looping && matches!(&event.data, DomEventData::Click(_)) {
            state.prevent_default();
        }
    }
}

type Init = Vec<(&'static str, Val)>;

fn mouse(e: &BlitzPointerEvent) -> Init {
    let button = match e.button {
        MouseEventButton::Main => 0.0,
        MouseEventButton::Auxiliary => 1.0,
        MouseEventButton::Secondary => 2.0,
        _ => 3.0,
    };
    vec![
        ("clientX", Val::Num(f64::from(e.coords.client_x))),
        ("clientY", Val::Num(f64::from(e.coords.client_y))),
        ("pageX", Val::Num(f64::from(e.coords.page_x))),
        ("pageY", Val::Num(f64::from(e.coords.page_y))),
        ("button", Val::Num(button)),
        ("shiftKey", Val::Bool(e.mods.shift())),
        ("ctrlKey", Val::Bool(e.mods.ctrl())),
        ("altKey", Val::Bool(e.mods.alt())),
        ("metaKey", Val::Bool(e.mods.meta())),
    ]
}

/// The viewport's size in CSS pixels: what `innerWidth`/`innerHeight` answer.
fn css_size(doc: &BaseDocument) -> (f64, f64) {
    let viewport = doc.viewport();
    let scale = viewport.scale_f64();
    (
        f64::from(viewport.window_size.0) / scale,
        f64::from(viewport.window_size.1) / scale,
    )
}

/// The `pointerdown`/`pointerup` that goes before a press's `mousedown`/`mouseup`: the mouse's
/// own fields plus the one mouse pointer (id 1, primary), pressed at half pressure.
fn pointer(data: &DomEventData) -> Option<(&'static str, Init)> {
    let (ty, e, pressure) = match data {
        DomEventData::MouseDown(e) => ("pointerdown", e, 0.5),
        DomEventData::MouseUp(e) => ("pointerup", e, 0.0),
        _ => return None,
    };
    let mut init = mouse(e);
    init.extend([
        ("pointerId", Val::Num(1.0)),
        ("pointerType", Val::Str("mouse".to_owned())),
        ("isPrimary", Val::Bool(true)),
        ("pressure", Val::Num(pressure)),
    ]);
    Some((ty, init))
}

/// The `pointermove` init for a move of the one mouse pointer: pressed at half pressure while a
/// button is held, as for `pointerdown`.
fn pointer_move(e: &BlitzPointerEvent) -> Init {
    let mut init = mouse(e);
    let held = e.buttons.bits();
    init.extend([
        ("buttons", Val::Num(f64::from(held))),
        ("pointerId", Val::Num(1.0)),
        ("pointerType", Val::Str("mouse".to_owned())),
        ("isPrimary", Val::Bool(true)),
        ("pressure", Val::Num(if held != 0 { 0.5 } else { 0.0 })),
    ]);
    init
}

/// How far one line of a line-counting wheel moves the page: the same 20 px blitz-dom scrolls by,
/// so a page's `deltaY` is the distance the turn would scroll.
const WHEEL_LINE_PX: f64 = 20.0;

/// The `wheel` init for a turn, in pixels (`deltaMode` 0, as Chromium reports). A wheel turned
/// toward the user (winit's negative `y`) scrolls down, which the DOM counts as a positive `deltaY`.
fn wheel(e: &BlitzWheelEvent) -> Init {
    let (x, y) = e.delta.to_pixels(WHEEL_LINE_PX);
    vec![
        ("clientX", Val::Num(f64::from(e.coords.client_x))),
        ("clientY", Val::Num(f64::from(e.coords.client_y))),
        ("pageX", Val::Num(f64::from(e.coords.page_x))),
        ("pageY", Val::Num(f64::from(e.coords.page_y))),
        ("button", Val::Num(0.0)),
        ("buttons", Val::Num(f64::from(e.buttons.bits()))),
        ("shiftKey", Val::Bool(e.mods.shift())),
        ("ctrlKey", Val::Bool(e.mods.ctrl())),
        ("altKey", Val::Bool(e.mods.alt())),
        ("metaKey", Val::Bool(e.mods.meta())),
        ("deltaX", Val::Num(-x)),
        ("deltaY", Val::Num(-y)),
        ("deltaZ", Val::Num(0.0)),
        ("deltaMode", Val::Num(0.0)),
    ]
}

/// The DOM event name and init data for the Blitz events pages listen to. A pointer move is a
/// `pointermove` and then its `mousemove`, both thinned out by [`JsHandler`] to one each
/// [`MOVE_GAP`]; the hover events come only when the element under the pointer changes.
fn describe(data: &DomEventData) -> Option<(&'static str, Init)> {
    Some(match data {
        DomEventData::Click(e) => ("click", mouse(e)),
        DomEventData::DoubleClick(e) => ("dblclick", mouse(e)),
        DomEventData::MouseDown(e) => ("mousedown", mouse(e)),
        DomEventData::MouseUp(e) => ("mouseup", mouse(e)),
        DomEventData::PointerMove(e) => ("pointermove", pointer_move(e)),
        DomEventData::Wheel(e) => ("wheel", wheel(e)),
        DomEventData::MouseMove(e) => ("mousemove", mouse(e)),
        DomEventData::MouseOver(e) => ("mouseover", mouse(e)),
        DomEventData::MouseOut(e) => ("mouseout", mouse(e)),
        DomEventData::MouseEnter(e) => ("mouseenter", mouse(e)),
        DomEventData::MouseLeave(e) => ("mouseleave", mouse(e)),
        DomEventData::KeyDown(e) | DomEventData::KeyUp(e) => {
            let ty = if matches!(data, DomEventData::KeyDown(_)) {
                "keydown"
            } else {
                "keyup"
            };
            (
                ty,
                vec![
                    ("key", Val::Str(e.key.to_string())),
                    ("code", Val::Str(e.code.to_string())),
                    ("repeat", Val::Bool(e.is_auto_repeating)),
                    ("shiftKey", Val::Bool(e.modifiers.shift())),
                    ("ctrlKey", Val::Bool(e.modifiers.ctrl())),
                    ("altKey", Val::Bool(e.modifiers.alt())),
                    ("metaKey", Val::Bool(e.modifiers.meta())),
                ],
            )
        }
        DomEventData::Input(e) => ("input", vec![("data", Val::Str(e.value.clone()))]),
        DomEventData::Focus(_) => ("focus", vec![]),
        DomEventData::Blur(_) => ("blur", vec![]),
        _ => return None,
    })
}

/// The checked state of a checkbox or radio; `None` for any other node.
fn checked(doc: &BaseDocument, id: NodeId) -> Option<bool> {
    doc.get_node(id)?.element_data()?.checkbox_input_checked()
}

/// The checkbox or radio a click at `node` will toggle, mirroring Blitz's default-action walk: the
/// click target, an `<input type=checkbox|radio>`, or the `<label>` an ancestor stands for. `None`
/// when the walk meets a text control or a `disabled` element first, where Blitz stops without a
/// toggle.
fn toggle_target(doc: &BaseDocument, node: NodeId) -> Option<NodeId> {
    for id in std::iter::once(node).chain(AncestorTraverser::new(doc, node)) {
        let Some(el) = doc.get_node(id).and_then(|n| n.element_data()) else {
            continue;
        };
        if el.has_attr(LocalName::from("disabled")) {
            return None;
        }
        if let SpecialElementData::TextInput(_) = el.special_data {
            return None;
        }
        match &*el.name.local {
            "input" => return toggles(doc, id, true).then_some(id),
            "label" => {
                return doc
                    .label_bound_input_element(id)
                    .map(|input| input.id)
                    .filter(|&input| toggles(doc, input, true));
            }
            _ => {}
        }
    }
    None
}

/// Whether Blitz's default-action walk, started at `node`, would call itself from inside a
/// `<label>`: the walk passes over everything it does not stop on until it reaches a label, and the
/// input that label is bound to is also one it does not stop on (not a text field, not a lowercase
/// checkbox or radio, not disabled) — so `handle_click` on that input walks back to the same label.
/// Blitz 0.3.0-beta.7 has no guard for that, and a click on a page's
/// `<label><input type=submit></label>` overflows the stack; the shell keeps that default action
/// from running and performs it itself.
fn recursive_label(doc: &BaseDocument, node: NodeId) -> bool {
    for id in std::iter::once(node).chain(AncestorTraverser::new(doc, node)) {
        let Some(el) = doc.get_node(id).and_then(|n| n.element_data()) else {
            continue;
        };
        if el.has_attr(LocalName::from("disabled"))
            || matches!(el.special_data, SpecialElementData::TextInput(_))
        {
            return false;
        }
        match &*el.name.local {
            // Blitz's walk stops here and never reaches the label: a link navigates, and the first
            // `<summary>` of a `<details>` toggles it.
            "a" if el.has_attr(LocalName::from("href")) => return false,
            "summary" if first_summary_of_details(doc, id) => return false,
            "input" => {
                if matches!(el.attr(LocalName::from("type")), Some("checkbox" | "radio")) {
                    return false;
                }
            }
            "label" => {
                let Some(bound) = doc.label_bound_input_element(id) else {
                    continue;
                };
                let Some(bound) = bound.element_data() else {
                    return false;
                };
                return !(bound.has_attr(LocalName::from("disabled"))
                    || matches!(bound.special_data, SpecialElementData::TextInput(_))
                    || matches!(
                        bound.attr(LocalName::from("type")),
                        Some("checkbox" | "radio")
                    ));
            }
            _ => {}
        }
    }
    false
}

/// Whether `id` is the first `<summary>` child of a `<details>`: the one Blitz's walk toggles the
/// details open for, and stops at.
fn first_summary_of_details(doc: &BaseDocument, id: NodeId) -> bool {
    let Some(parent) = doc.get_node(id).and_then(|n| n.parent) else {
        return false;
    };
    let Some(parent_node) = doc.get_node(parent) else {
        return false;
    };
    parent_node
        .element_data()
        .is_some_and(|el| &*el.name.local == "details")
        && parent_node.children.iter().copied().find(|child| {
            doc.get_node(*child)
                .and_then(|n| n.element_data())
                .is_some_and(|el| &*el.name.local == "summary")
        }) == Some(id)
}

impl JsHandler<'_> {
    /// The `submit` a click on a submit button, or Enter in a text field, is about to cause: fired on the
    /// form; true when a listener prevented it. A key's form is the one the field names with `form=` or,
    /// failing that, its nearest ancestor; a click's is the ancestor form a click submits. An Enter that
    /// implicit submission blocks is refused before this runs, so no `submit` fires for it.
    fn submit(&self, chain: &[NodeId], doc: &dyn Document, key: bool) -> bool {
        let d = doc.inner();
        let tag = |i: usize| {
            d.get_node(chain[i])
                .and_then(|n| n.element_data())
                .map(|e| {
                    (
                        e.name.local.to_string(),
                        e.attr(blitz_dom::LocalName::from("type")),
                    )
                })
        };
        let trigger = (0..chain.len()).find(|&i| match tag(i) {
            Some((t, ty)) if key => {
                t == "input" && !matches!(ty, Some("submit" | "button" | "checkbox" | "radio"))
            }
            Some((t, ty)) => {
                (t == "button" && !matches!(ty, Some("button" | "reset")))
                    || (t == "input"
                        && (ty == Some("submit")
                            || ty.is_some_and(|ty| ty.eq_ignore_ascii_case("image"))))
            }
            None => false,
        });
        let Some(i) = trigger else { return false };
        // A key's form is the one the field names with `form=`, else its nearest ancestor; a click's
        // is the ancestor form Blitz itself submits.
        let form = if key {
            enter_form(&d, chain[i])
        } else {
            (i..chain.len())
                .find(|&j| tag(j).is_some_and(|(t, _)| t == "form"))
                .map(|j| chain[j])
        };
        let Some(form) = form else { return false };
        drop(d);
        // The event's path is the form and its ancestors when the form is on the chain; a form the
        // field names from outside it is the event's whole path.
        match chain.iter().position(|&id| id == form) {
            Some(at) => {
                self.js
                    .dispatch("submit", true, &chain[at..], &[])
                    .prevented
            }
            None => self.js.dispatch("submit", true, &[form], &[]).prevented,
        }
    }
}

impl EventHandler for JsHandler<'_> {
    fn handle_event(
        &mut self,
        chain: &[NodeId],
        event: &mut DomEvent,
        doc: &mut dyn Document,
        state: &mut EventState,
    ) {
        let Some((ty, init)) = describe(&event.data) else {
            return;
        };
        match ty {
            "pointermove" => {
                let (last, _) = self.moves.get();
                let now = event.timestamp;
                let due = last.is_none_or(|last| now < last || now - last >= MOVE_GAP);
                self.moves.set((if due { Some(now) } else { last }, due));
                if !due {
                    return;
                }
            }
            // A cancelled `pointerdown` holds back its press's mouse events until the `pointerup`,
            // moves included.
            "mousemove" if !self.moves.get().1 || MOUSE_HELD_BACK.with(Cell::get) => return,
            _ => {}
        }
        if ty == "click" {
            // No record survives a click whose default action never runs.
            BEFORE_TOGGLE.with(|slot| slot.set(None));
        }
        // Read the toggle's result before the page's `input` listeners can move the state again:
        // `change` reports the flip Blitz applied, not what a listener made of it.
        let toggled = ty == "input"
            && BEFORE_TOGGLE.with(Cell::take).is_some_and(|(id, before)| {
                chain[0] == id && checked(&doc.inner(), id).is_some_and(|after| after != before)
            });
        if let Some((pty, pinit)) = pointer(&event.data) {
            let cancelled = self.js.dispatch(pty, true, chain, &pinit).prevented;
            let held_back = if pty == "pointerdown" {
                MOUSE_HELD_BACK.with(|h| h.set(cancelled));
                cancelled
            } else {
                MOUSE_HELD_BACK.with(Cell::take)
            };
            // Only the page's compatibility mouse event is skipped; Blitz's own handling of the
            // press (focus, the click it builds from down and up) goes on.
            if held_back {
                return;
            }
        }
        let out = self.js.dispatch(ty, event.bubbles, chain, &init);
        if toggled {
            // Blitz has no `change`: the control it just toggled gets one after the `input` it
            // queued for it, as a browser fires for an activation that moved the state.
            self.js.dispatch("change", true, chain, &[]);
        }
        if out.stopped {
            state.stop_propagation();
        }
        let mut prevented = out.prevented;
        if !prevented {
            let is_enter =
                matches!(&event.data, DomEventData::KeyDown(k) if k.key.to_string() == "Enter");
            let click = match &event.data {
                DomEventData::Click(e) => Some((e.coords.page_x, e.coords.page_y)),
                _ => None,
            };
            if click.is_some() || is_enter {
                // Implicit submission is the shell's decision: Blitz's own counts a form's text
                // fields its own way (a control with no `type` not at all, a submit button ignored).
                // A blocked Enter fires no `submit` at all, as a browser's implicit submission does
                // nothing there.
                if is_enter
                    && let Some(form) = enter_form(&doc.inner(), chain[0])
                    && implicit_submission_blocked(&doc.inner(), form)
                {
                    state.prevent_default();
                    return;
                }
                prevented = self.submit(chain, doc, is_enter);
                if !prevented {
                    // A submit the document's `form-action` refuses sends nothing: a click's or Enter's
                    // default action is what would send it, so it is prevented here — a scripted
                    // `form.submit()` is refused at the submit choke point instead. A click counts
                    // anywhere inside its submit control, and Enter counts in a text field, which is
                    // what Blitz treats as the submit.
                    let refused = if is_enter {
                        enter_submit_action(&doc.inner(), chain[0]).is_some_and(|action| {
                            !form_action_allowed(&doc.inner(), self.policy.as_ref(), &action)
                        })
                    } else {
                        // A click can meet more than one submit control (a button over an input):
                        // Blitz submits every one it meets, so every action is held to the policy.
                        click_submit_actions(&doc.inner(), chain[0])
                            .iter()
                            .any(|action| {
                                !form_action_allowed(&doc.inner(), self.policy.as_ref(), action)
                            })
                    };
                    if refused {
                        state.prevent_default();
                        return;
                    }
                    if is_enter {
                        // Blitz would submit the nearest ancestor form; the owner may be the one the
                        // field names, so the shell queues the implicit submission itself and takes
                        // the default action away from Blitz. Only a control with a form owner
                        // submits: Enter in a `<textarea>` is a newline, as on a page with no script.
                        if enter_form(&doc.inner(), chain[0]).is_some() {
                            state.prevent_default();
                            queue_enter_submit(&doc.inner(), chain[0], self.policy.as_ref());
                        }
                    } else {
                        // P2-4: the snapshot taken before this event reached the page is stale once its listeners
                        // have run (a token filled in on click, a normalised field), so it is taken again now,
                        // before the submit that follows reads it.
                        snapshot_form(&doc.inner(), chain[0], click);
                        queue_file_form(&doc.inner(), chain[0], is_enter, click);
                        // Blitz's click handler has no `<input type=image>` branch; the shell
                        // submits the image button itself, with the snapshot above.
                        submit_image(&doc.inner(), chain[0]);
                        if recursive_label(&doc.inner(), chain[0]) {
                            // Blitz's own walk would call itself from inside the label; submit
                            // here and keep the default action (the recursion) from running.
                            submit_click_default(&doc.inner(), chain[0]);
                            state.prevent_default();
                        }
                    }
                }
            }
        }
        if prevented {
            state.prevent_default();
        }
        if ty == "click" && !prevented {
            CLICK_THROUGH.with(|slot| slot.set(Some(chain[0])));
            let inner = doc.inner();
            BEFORE_TOGGLE.with(|slot| {
                slot.set(
                    toggle_target(&inner, chain[0])
                        .and_then(|id| checked(&inner, id).map(|before| (id, before))),
                )
            });
        }
    }
}
