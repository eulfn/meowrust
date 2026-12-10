# Alpha: what it means, where it stands, what is left

Checked against `origin/staging` at `8433a41` (2026-12-10). Every status below names the file or test that backs it.
"Window-free" means the test drives the shell logic (`Navigator`, `LinkNav`, `PageDoc`, `Tabs`) with no compositor; none of
these tests prove what a window shows, and this checking machine has only llvmpipe, no usable wgpu adapter
(`crates/meow-shell/tests/failure_paths.rs` covers that failure path). Statuses: **done** = a test proves the
behaviour at the level stated, **partial** = works with a named gap, **missing** = nothing proves it.

## What "alpha" means

The owner's definition (docs/HANDOFF.md, "Alpha = all of these work on ordinary websites"): type a URL and load it
(http/https); render HTML + CSS readably; click links; back/forward/reload; scroll; several tabs; text input and simple
forms; basic JavaScript; does not crash on bad pages. "Each item gets a test or a scripted check before it counts."
docs/MILESTONES.md maps each item to a milestone (M2-M7) and M8 is the no-new-feature performance pass.

## Milestone exit criteria (M0-M8)

| milestone | exit criteria in docs/MILESTONES.md | state on staging |
|---|---|---|
| M0 pilot | gate, `meow dump` title, `bench/baseline.json`, offline `cargo test` | done 2026-12-09 per MILESTONES.md; `scripts/gate.sh` still prints `GATE ok` |
| M1 research | stack decision, versions, R23-R25 | done: `docs/DECISIONS.md`, `docs/findings/` (F001-F010) |
| M2 real window | `scripts/headless_window.sh` exit 0 on a GPU adapter; one wgpu | proven once on Intel Iris Xe (docs/PROGRESS.md, "M2 headless window proof"); not re-runnable here; `tests/window_path.rs` is the cargo form |
| M3 navigation | `--test history`, `--test subresources` | tests moved: history logic is `crates/meow-nav/tests/history.rs` and `crates/meow-shell/tests/navigation.rs`; `subresources.rs` exists. MILESTONES.md still names `meow-shell --test history`, which does not exist (doc drift) |
| M4 interaction | `--test interaction` | `crates/meow-shell/tests/interaction.rs` exists |
| M5 tabs and forms | `--test tabs_forms`, `--test forms_post` | `tabs_forms.rs` exists; `forms_post` is now `post_forms.rs` (doc drift) |
| M6 JavaScript | `cargo test -p meow-js` | `crates/meow-js/tests/` (budgets, dom, events, fetch, localstorage) |
| M7 robustness | `--test bad_pages`, offline workspace tests, `CONFORMANCE ok` line | `bad_pages.rs`, `crates/meow-corpus/tests/`, `crates/meow-conformance/tests/conformance.rs`; the gate skips conformance with a `SKIP` line when `ref/wpt` is absent (KNOWN_ISSUES.md) |
| M8 performance | `--perf`, `text` stage improved or justified, numbers in PROGRESS | D26 (vendored fontique) and D43; `docs/findings/010-m8-first-measurement.md`, PROGRESS.md "M8 start" |

Human steps: only M2's is recorded (PROGRESS.md: "R30(b) ... done by the ORCH orchestrator"). The human steps MILESTONES.md
asks for in M3, M4, M5, M6 are **not recorded** in docs/PROGRESS.md.

## Alpha feature checklist

| # | feature | status | proof | gap |
|---|---|---|---|---|
| 1 | type a URL, load http/https | **done** (logic) | `crates/meow-nav/tests/history.rs` (`entry_table`, `entry_rejections`); `crates/meow-shell/tests/navigation.rs` (`entry_loads_and_pushes_history`, `a_failed_load_is_an_error_page_and_not_in_history`, `a_redirected_page_bases_links_history_and_its_url_on_the_final_url`); `crates/meow-net/tests/` (`net.rs`, `tls.rs`, `http_cache.rs`) | the address bar is a title-bar entry mode, not a drawn field (KNOWN_ISSUES.md, D20); navigation blocks the UI thread up to the fetch timeout; no real keypress test |
| 2 | render HTML + CSS readably | **partial** | `crates/meow-shell/tests/subresources.rs` (`linked_stylesheet_and_image_load_and_apply`); `crates/meow-css-smoke/tests/layout.rs` (`layout_matches_the_hand_derived_boxes`); `crates/meow-shell/tests/window_path.rs` (window opens, 2 frames, needs a compositor); `scripts/headless_window.sh` | pixels are only proven by the human step of 2026-12-10 on one machine; `<img>` is PNG only (`crates/meow-shell/Cargo.toml` enables `image` feature `png`; KNOWN_ISSUES.md); `crates/meow-shell/tests/image_docs.rs` covers PNG |
| 3 | click links | **done** (logic) | `crates/meow-shell/tests/interaction.rs` (`a_click_queues_the_resolved_url_and_wakes_the_loop`, `a_fragment_link_scrolls_and_does_not_navigate`, `go_refuses_unsupported_schemes_and_http_to_file_without_a_request`, `two_fast_clicks_keep_only_the_last`); `tabs_forms.rs` (`a_link_resolves_for_a_background_tab`) | a real click in a window is untested headless (KNOWN_ISSUES.md M4 and M5 entries); `target=_blank` opens in place |
| 4 | back / forward / reload | **done** (logic) | `crates/meow-nav/tests/history.rs` (`back_forward_reload_and_ends`, `push_after_back_truncates_forward`); `navigation.rs` (`an_entry_after_back_drops_forward`, `alt_home_f5_and_escape_map_to_the_right_actions`, `mouse_side_buttons_map_to_history_actions`) | key presses into a window untested |
| 5 | scroll | **partial** | `interaction.rs` (`keys_map_to_scrolls`, `scrolls_move_and_clamp_the_viewport`) | wheel scrolling is blitz-shell's and has no test here (KNOWN_ISSUES.md M4 entry) |
| 6 | several tabs | **done** (logic) | `tabs_forms.rs` (`tabs_open_switch_and_close`, `each_tab_has_its_own_history`, `tab_keys`, `zoom_is_per_tab_and_kept_across_switching_and_navigation`) | no visible tab strip (title only); the swap path runs only in a real window |
| 7 | text input and simple forms | **partial** | `tabs_forms.rs` (`clicking_a_text_field_focuses_it_and_keys_edit_it`, `a_get_form_submits_with_the_submit_button`, `enter_in_a_lone_text_field_submits_the_form`, `a_post_form_queues_its_encoded_body`, `a_multipart_form_queues_multipart_parts`); `post_forms.rs` (`a_login_form_posts_a_body_and_the_cookie_rides_the_next_get`); `crates/meow-net/tests/post.rs`, `cookies.rs` | `file://` forms do nothing, no file part in multipart, the submit button's own name=value is left out (KNOWN_ISSUES.md M5 entry) |
| 8 | basic JavaScript | **done** (with limits) | `crates/meow-js/tests/` (`dom.rs`, `events.rs`, `fetch.rs`, `localstorage.rs`, `budgets.rs`); `crates/meow-shell/tests/js.rs`, `js_events.rs` (`a_click_listener_changes_the_page`, `the_500ms_timer_fires_on_tick_not_before`, `prevent_default_on_a_link_stops_navigation`), `js_fetch.rs` | DOM subset only (list in KNOWN_ISSUES.md); one `innerHTML` call can run for minutes past the budget (KNOWN_ISSUES.md, J2 "partly open"); the KNOWN_ISSUES.md line "no fetch/XHR" is out of date: `fetch` has tests (`meow-js/tests/fetch.rs`) |
| 9 | does not crash on bad pages | **partial** | `crates/meow-shell/tests/bad_pages.rs` (`hostile_pages_do_not_panic_or_hang`); `crates/meow-corpus/tests/corpus.rs`, `js_corpus.rs`; `crates/meow-shell/tests/crash_report.rs`; `crates/meow-shell/tests/failure_paths.rs` (404, missing file, oversize body, no display, no adapter exit 1 with a named cause); `crates/meow-conformance/tests/conformance.rs` (parser regression guard, not the crash check) | KNOWN_ISSUES.md: deep nesting was fixed (B2) but one `innerHTML` call can still stall; the conformance suite is skipped without `ref/wpt` |

Beyond the list and already in the tree, each with its own test file: cookies (`meow-net/tests/cookies.rs`), an HTTP
cache (`http_cache.rs`), error pages (`meow-nav/tests/error_page.rs`), page titles and meta refresh
(`meow-nav/tests/page_meta.rs`), bookmarks and history pages (`meow-shell/tests/bookmarks.rs`, `start_page.rs`),
downloads (`downloads.rs`), text selection (`selection.rs`).

## Not proven on this machine

Anything that needs a GPU or a compositor was not run by the author of this file: `window_path.rs`,
`scripts/headless_window.sh`, and every visual claim. Only `scripts/gate.sh` was run (see the report in
`build-out/alpha-status.md`).

## Before an "alpha 1" tag

Nothing in the repository tags a release yet (`git tag` shows none besides `m1`); `scripts/release.sh` builds the
single-user tarball (docs/INSTALL.md). What each item below would need:

1. **Re-run the window proof on a GPU machine**: `scripts/headless_window.sh` and the real-window human steps for M3-M6
   (type a URL, click, scroll, switch tabs, submit a form, see a script change the page), recorded in docs/PROGRESS.md.
   Today only M2's step is recorded.
2. **Fix the stale milestone text**: the test names in M3 and M5 above; KNOWN_ISSUES.md's JavaScript line.
3. **Close the user-visible gaps that make "ordinary websites" fail**: JPEG/GIF/WebP images (KNOWN_ISSUES.md `<img>`
   entry); navigation on the UI thread (a slow server freezes the window); a visible tab strip and address field are
   polish, not blockers, but the title-bar address entry is the only input path.
4. **The JS stall** (J2): one `innerHTML` call past the budget.
5. **Conformance data**: vendor or document `ref/wpt` so the gate does not print `SKIP`.
6. **A tag decision**: name, and whether `scripts/gate.sh --perf` must pass on the tagged tree (M8's exit criterion).
