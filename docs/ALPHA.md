# Alpha: what it means, where it stands, what is left

Checked against `origin/staging` at `fef01ea` (2026-12-11). Every status below names a file or a test that
exists in this tree; this refresh walked every `crates/*/tests/*.rs` and checked each named test function
against its file rather than trusting the previous text. Where a claim had no test, it says so.
Checked against `origin/staging` at `762e4c6` (2026-12-11). Every status below names a file or a test
function that exists in this tree; `bash scripts/docs_check.sh` extracts every `crates/*/tests/*.rs` path and
every backticked test-function name from this file and fails the gate if one of them is gone. Where a claim
had no test, it says so.

"Window-free" means the test drives the shell's logic (`Navigator`, `LinkNav`, `PageDoc`, `Tabs`, `UrlEntry`)
with no compositor. The headless window proof *is* runnable on this machine (Intel Iris Xe, Vulkan) and was
run for this refresh — `bash scripts/headless_window.sh` prints
`PROVED rendered=2 adapter='adapter: Intel(R) Iris(R) Xe Graphics (TGL GT2) Vulkan IntegratedGpu'` — but that
proves that a window opens and draws two frames, not what those frames look like. Statuses: **done** = a test
proves the behaviour at the level stated, **partial** = works with a named gap, **no proof** = the code exists
and nothing tests it.

## What "alpha" means

The owner's definition (docs/HANDOFF.md, "Alpha = all of these work on ordinary websites"): type a URL and load
it (http/https); render HTML + CSS readably; click links; back/forward/reload; scroll; several tabs; text input
and simple forms; basic JavaScript; does not crash on bad pages. "Each item gets a test or a scripted check
before it counts." docs/MILESTONES.md maps each item to a milestone (M2-M7); M8 is the performance pass.

## Milestone exit criteria (M0-M8)

| milestone | exit criteria in docs/MILESTONES.md | state on staging |
|---|---|---|
| M0 pilot | gate, `meow dump` title, `bench/baseline.json`, offline `cargo test` | done; `crates/meow-cli/tests/dump.rs`, `crates/meow-cli/tests/bench_pages.rs`, `scripts/gate.sh` still prints `GATE ok` |
| M1 research | stack decision, versions, R23-R25 | done: `docs/DECISIONS.md`, `docs/findings/` (F001-F014) |
| M2 real window | `scripts/headless_window.sh` exit 0 on a GPU adapter; one wgpu | proven on Intel Iris Xe during this refresh, and `crates/meow-shell/tests/window_path.rs` is the cargo form; `crates/meow-shell/tests/failure_paths.rs` covers no compositor and no adapter |
| M3 navigation | `meow-nav --test history`, `meow-shell --test navigation`, `--test subresources` | `crates/meow-nav/tests/history.rs`, `crates/meow-shell/tests/navigation.rs`, `crates/meow-shell/tests/subresources.rs` |
| M4 interaction | `--test interaction` | `crates/meow-shell/tests/interaction.rs` |
| M5 tabs and forms | `--test tabs_forms`, `--test post_forms` | `crates/meow-shell/tests/tabs_forms.rs` and `crates/meow-shell/tests/post_forms.rs` |
| M6 JavaScript | `cargo test -p meow-js` | `crates/meow-js/tests/`: `dom.rs`, `events.rs`, `fetch.rs`, `localstorage.rs`, `budgets.rs`, `storage_disk.rs`, `storage_hardening.rs`, `script_fetch.rs`, `compat_globals.rs`, `compat_interfaces.rs`, `url_and_media.rs` |
| M7 robustness | `--test bad_pages`, offline workspace tests, `CONFORMANCE ok` line | `crates/meow-shell/tests/bad_pages.rs`, `crates/meow-corpus/tests/`, `crates/meow-conformance/tests/conformance.rs`; the conformance step prints `SKIP` when `ref/wpt` is absent (KNOWN_ISSUES.md) |
| M8 performance | `--perf`, staged numbers in PROGRESS | `scripts/bench.sh`, `docs/findings/010-m8-first-measurement.md`, D26/D43; `docs/findings/014-load-speed.md` is the 2026-12-11 pass (script fetching) |
| M3 navigation | `crates/meow-nav/tests/history.rs`, `crates/meow-shell/tests/subresources.rs` | history logic is `crates/meow-nav/tests/history.rs`, the shell side is `crates/meow-shell/tests/navigation.rs`; `crates/meow-shell/tests/subresources.rs` exists; docs/MILESTONES.md now names the same two test files |
| M4 interaction | `crates/meow-shell/tests/interaction.rs` | `crates/meow-shell/tests/interaction.rs` |
| M5 tabs and forms | `crates/meow-shell/tests/tabs_forms.rs`, `crates/meow-shell/tests/post_forms.rs` | `crates/meow-shell/tests/tabs_forms.rs` and `crates/meow-shell/tests/post_forms.rs`; docs/MILESTONES.md now names the same two test files |
| M6 JavaScript | `cargo test -p meow-js` | `crates/meow-js/tests/`: `dom.rs`, `events.rs`, `fetch.rs`, `localstorage.rs`, `budgets.rs`, `storage_disk.rs`, `storage_hardening.rs`, `script_fetch.rs`, `compat_globals.rs`, `compat_interfaces.rs`, `url_and_media.rs`, `custom_elements.rs`, `dom_members.rs`, `node_handles.rs`, `page_refill.rs`, `tree_depth.rs`, `url_attributes.rs`, `url_spec.rs` |
| M7 robustness | `crates/meow-shell/tests/bad_pages.rs`, offline workspace tests, `CONFORMANCE ok` line | `crates/meow-shell/tests/bad_pages.rs`, `crates/meow-corpus/tests/`, `crates/meow-conformance/tests/conformance.rs`; since D119 the conformance step fails the gate on `SKIP` unless `MEOW_ALLOW_SKIP=1` (KNOWN_ISSUES.md) |
| M8 performance | `scripts/gate.sh --perf`, staged numbers in PROGRESS | `scripts/bench.sh`, `docs/findings/010-m8-first-measurement.md`, D26/D43; `docs/findings/014-load-speed.md` is the 2026-12-11 pass (script fetching) |

Human steps: M2's is recorded in docs/PROGRESS.md. The human steps MILESTONES.md asks for in M3-M6 are still
**not recorded** there; the window-free tests cover the same logic, not the same keys.

## Alpha feature checklist

| # | feature | status | proof | gap |
|---|---|---|---|---|
| 1 | type a URL, load http/https | **done** (logic) | `crates/meow-nav/tests/history.rs` (`entry_table`, `entry_rejections`); `crates/meow-nav/tests/properties.rs` (parse_entry never panics, an http URL round-trips); `crates/meow-shell/tests/navigation.rs` (`entry_loads_and_pushes_history`, `a_failed_load_is_an_error_page_and_not_in_history`, `a_redirected_page_bases_links_history_and_its_url_on_the_final_url`); `crates/meow-net/tests/net.rs`, `crates/meow-net/tests/http_cache.rs`, `crates/meow-net/tests/redirects.rs`; `crates/meow-cli/tests/url.rs` | the address bar is a title-bar entry mode, not a drawn field (KNOWN_ISSUES.md, D20); a navigation now fetches on a worker thread (D94), so a slow server no longer freezes the window — `crates/meow-shell/tests/loading.rs` (`a_stalled_load_runs_on_a_worker_and_stopping_it_lands_nothing`, `a_stopped_history_move_leaves_the_position_where_it_was`) — but there is no drawn progress or cancel, and no real keypress test |
| 2 | render HTML + CSS readably | **partial** | `crates/meow-shell/tests/subresources.rs` (`linked_stylesheet_and_image_load_and_apply`); `crates/meow-css-smoke/tests/layout.rs` (`layout_matches_the_hand_derived_boxes`); `crates/meow-shell/tests/window_path.rs`; `scripts/headless_window.sh` (run for this refresh) | no pixel comparison: "readably" is a human judgement, recorded once (2026-12-10); `<img>` decodes PNG only (`crates/meow-shell/Cargo.toml` enables the `image` crate's `png` feature, KNOWN_ISSUES.md) |
| 3 | click links | **done** (logic) | `crates/meow-shell/tests/interaction.rs` (`a_click_queues_the_resolved_url_and_wakes_the_loop`, `a_fragment_link_scrolls_and_does_not_navigate`, `go_refuses_unsupported_schemes_and_http_to_file_without_a_request`, `two_fast_clicks_keep_only_the_last`); `crates/meow-shell/tests/tabs_forms.rs` (`a_link_resolves_for_a_background_tab`, `a_target_blank_link_opens_a_background_tab_and_leaves_this_one`) | a real click in a window is untested headless (KNOWN_ISSUES.md); `target=_blank` opens a background tab, but a form with `target=_blank` still submits in place |
| 4 | back / forward / reload | **done** (logic) | `crates/meow-nav/tests/history.rs` (`back_forward_reload_and_ends`, `push_after_back_truncates_forward`); `crates/meow-shell/tests/navigation.rs` (`an_entry_after_back_drops_forward`, `alt_home_f5_and_escape_map_to_the_right_actions`, `mouse_side_buttons_map_to_history_actions`), and `history.rs` again for `Reached::Post` (a POST target is not re-sent) | key presses into a window untested |
| 5 | scroll | **partial** | `crates/meow-shell/tests/interaction.rs` (`keys_map_to_scrolls`, `scrolls_move_and_clamp_the_viewport`) | wheel scrolling is blitz-shell's and has no test here (KNOWN_ISSUES.md) |
| 6 | several tabs | **done** (logic) | `crates/meow-shell/tests/tabs_forms.rs` (`tabs_open_switch_and_close`, `each_tab_has_its_own_history`, `tab_keys`, `zoom_is_per_tab_and_kept_across_switching_and_navigation`); `crates/meow-shell/tests/session.rs` (the saved tabs round-trip in order, a missing or corrupt file is no session) | no visible tab strip (the title carries the label); the swap path runs only in a real window, and the reopen at launch is `main.rs`'s own code with no test (the saved tabs' file round-trip is what `session.rs` proves) |
| 7 | text input and simple forms | **partial** | `crates/meow-shell/tests/form_controls.rs` (`a_post_carries_every_successful_control`, `the_clicked_submit_control_is_the_one_sent`, `enter_in_a_text_field_submits_the_whole_form`, `a_label_click_submits_the_form_its_control_belongs_to`, `a_control_that_names_the_form_from_outside_is_sent_in_tree_order`); `crates/meow-shell/tests/tabs_forms.rs` (`clicking_a_text_field_focuses_it_and_keys_edit_it`, `a_get_form_submits_with_the_submit_button`, `a_multipart_form_queues_multipart_parts`); `crates/meow-shell/tests/post_forms.rs`; `crates/meow-net/tests/post.rs`, `crates/meow-net/tests/cookies.rs` | `file://` forms do nothing; no file part in multipart; `<input type=image>`'s `.x`/`.y` is missing (a disabled `<fieldset>`'s controls and CRLF POST bodies are done: `form_controls.rs`) (KNOWN_ISSUES.md) |
| 7 | text input and simple forms | **partial** | `crates/meow-shell/tests/form_controls.rs` (`a_post_carries_every_successful_control`, `the_clicked_submit_control_is_the_one_sent`, `enter_in_a_text_field_submits_the_whole_form`, `a_label_click_submits_the_form_its_control_belongs_to`, `a_control_that_names_the_form_from_outside_is_sent_in_tree_order`); `crates/meow-shell/tests/tabs_forms.rs` (`clicking_a_text_field_focuses_it_and_keys_edit_it`, `a_get_form_submits_with_the_submit_button`, `a_multipart_form_queues_multipart_parts`); `crates/meow-shell/tests/post_forms.rs`; `crates/meow-net/tests/post.rs`, `crates/meow-net/tests/cookies.rs` | a form on a `file://` page GETs a `file:` action with its query and refuses a POST (`crates/meow-shell/tests/file_forms.rs`); no file part in multipart; `<input type=image>`'s `.x`/`.y`, a control in a disabled `<fieldset>` and CRLF-normalised POST bodies are missing (KNOWN_ISSUES.md) |
| 8 | basic JavaScript | **done** (with limits) | `crates/meow-js/tests/` (`dom.rs`, `events.rs`, `fetch.rs`, `localstorage.rs`, `budgets.rs`, `storage_disk.rs`, `storage_hardening.rs`, `script_fetch.rs`, `compat_globals.rs`, `compat_interfaces.rs`); `crates/meow-shell/tests/js.rs`, `crates/meow-shell/tests/js_events.rs` (`a_click_listener_changes_the_page`, `the_500ms_timer_fires_on_tick_not_before`, `prevent_default_on_a_link_stops_navigation`), `crates/meow-shell/tests/js_fetch.rs` | a DOM subset (list in KNOWN_ISSUES.md); no modules, no `async`/`defer`, no XHR, no `IndexedDB`; one `innerHTML` call can run past the budget (KNOWN_ISSUES.md, J2) |
| 7 | text input and simple forms | **partial** | `crates/meow-shell/tests/form_controls.rs` (`a_post_carries_every_successful_control`, `the_clicked_submit_control_is_the_one_sent`, `enter_in_a_text_field_submits_the_whole_form`, `a_label_click_submits_the_form_its_control_belongs_to`, `a_control_that_names_the_form_from_outside_is_sent_in_tree_order`); `crates/meow-shell/tests/tabs_forms.rs` (`clicking_a_text_field_focuses_it_and_keys_edit_it`, `a_get_form_submits_with_the_submit_button`, `a_multipart_form_queues_multipart_parts`); `crates/meow-shell/tests/post_forms.rs`; `crates/meow-net/tests/post.rs`, `crates/meow-net/tests/cookies.rs` | `file://` forms do nothing; no file part in multipart; `<input type=image>`'s `.x`/`.y`, a control in a disabled `<fieldset>` and CRLF-normalised POST bodies are missing (KNOWN_ISSUES.md) |
| 8 | basic JavaScript | **done** (with limits) | `crates/meow-js/tests/` (`dom.rs`, `events.rs`, `fetch.rs`, `xhr.rs`, `localstorage.rs`, `budgets.rs`, `storage_disk.rs`, `storage_hardening.rs`, `script_fetch.rs`, `compat_globals.rs`, `compat_interfaces.rs`); `crates/meow-shell/tests/js.rs`, `crates/meow-shell/tests/js_events.rs` (`a_click_listener_changes_the_page`, `the_500ms_timer_fires_on_tick_not_before`, `prevent_default_on_a_link_stops_navigation`), `crates/meow-shell/tests/js_fetch.rs` | a DOM subset (list in KNOWN_ISSUES.md); no modules, no `async`/`defer`, `XMLHttpRequest` asynchronous and text-only, no `IndexedDB`; one `innerHTML` call can run past the budget (KNOWN_ISSUES.md, J2) |
| 9 | does not crash on bad pages | **partial** | `crates/meow-shell/tests/bad_pages.rs` (`hostile_pages_do_not_panic_or_hang`); `crates/meow-corpus/tests/corpus.rs`, `crates/meow-corpus/tests/js_corpus.rs`; `crates/meow-shell/tests/crash_report.rs` (a real panic writes a report and exits 1); `crates/meow-shell/tests/failure_paths.rs` (404, missing file, oversize body, no display, no adapter — each exit 1 with a named cause); `crates/meow-shell/tests/deep_pages.rs` (a 20 000-level page is refused, not laid out), `crates/meow-shell/tests/depth_scan.rs` (the scan against the tree the parser builds), `crates/meow-shell/tests/depth_abort.rs` (`--ignored`: 20 000 self-closing divs and 4 096 nested tables refused), `crates/meow-shell/tests/depth_html5lib.rs` (the scan over all 1 973 html5lib cases) | deep *markup* is capped by a scan in front of the parser; a DOM a *script* builds is not (KNOWN_ISSUES.md); one `innerHTML` call can still stall |
| 4 | back / forward / reload | **done** (logic) | `crates/meow-nav/tests/history.rs` (`back_forward_reload_and_ends`, `push_after_back_truncates_forward`); `crates/meow-shell/tests/navigation.rs` (`an_entry_after_back_drops_forward`, `alt_home_f5_and_escape_map_to_the_right_actions`, `mouse_side_buttons_map_to_history_actions`), and `history.rs` again for `Reached::Post` (a POST target is not re-sent); `crates/meow-shell/tests/js_events.rs` (`assigning_location_navigates`, `location_replace_reload_and_document_location_navigate`) | key presses into a window untested |
| 5 | scroll | **done** (logic) | `crates/meow-shell/tests/interaction.rs` (`keys_map_to_scrolls`, `scrolls_move_and_clamp_the_viewport`) | no real key or wheel event in a headless window |
| 6 | tabs | **partial** | `crates/meow-shell/tests/tabs_forms.rs` (`tabs_open_switch_and_close`, `each_tab_has_its_own_history`, `tab_keys`); `crates/meow-shell/tests/session.rs` (`a_saved_session_round_trips_in_order`, `a_corrupt_file_is_no_session`, `a_restored_text_body_stays_text_and_the_markup_in_it_stays_inert`) | no visible tab strip (the title carries the label); the swap path runs only in a real window, and the reopen at launch is `main.rs`'s own code with no test |
| 7 | text input and simple forms | **done** (logic) | `crates/meow-shell/tests/form_controls.rs` (`a_post_carries_every_successful_control`, `the_clicked_submit_control_is_the_one_sent`, `a_control_that_names_the_form_from_outside_is_sent_in_tree_order`, `blitz_toggles_checkboxes_and_radios`); `crates/meow-js/tests/dom_members.rs` (`matches_and_closest`); `crates/meow-shell/tests/post_forms.rs` | forms need http(s), and the smaller rules in KNOWN_ISSUES.md are still missing; a real keypress is untested |
| 8 | basic JavaScript | **done** (with limits) | `crates/meow-js/tests/` (`dom.rs`, `events.rs`, `fetch.rs`, `localstorage.rs`, `budgets.rs`, `storage_disk.rs`, `storage_hardening.rs`, `script_fetch.rs`, `compat_globals.rs`, `compat_interfaces.rs`, `url_and_media.rs`, `custom_elements.rs` (`define_upgrades_existing_and_later_elements_and_resolves_when_defined`), `dom_members.rs` (`prepend_append_before_after_replace_and_remove`, `matches_and_closest`), `node_handles.rs`, `page_refill.rs`, `tree_depth.rs`, `url_attributes.rs`, `url_spec.rs`); `crates/meow-shell/tests/js_events.rs` (`a_click_listener_changes_the_page`, `the_500ms_timer_fires_on_tick_not_before`, `prevent_default_on_a_link_stops_navigation`); `crates/meow-shell/tests/js_fetch.rs` | a DOM subset (list in KNOWN_ISSUES.md); no modules, no `async`/`defer`, no XHR, no `IndexedDB`; one `innerHTML` call can run past the budget (KNOWN_ISSUES.md, J2) |
| 9 | does not crash on bad pages | **partial** | `crates/meow-shell/tests/bad_pages.rs`, `crates/meow-corpus/tests/`, `crates/meow-conformance/tests/conformance.rs`; `crates/meow-shell/tests/script_depth.rs` (`a_script_built_tree_is_held_to_the_markup_depth_limit`, `a_timer_built_tree_is_refused_before_the_next_style_pass`, `the_refusal_swapped_in_keeps_the_pages_base_and_viewport`) | deep *markup* and a script-built deep DOM are both capped now (D102); one `innerHTML` call can still stall, and the corpus's `j5_2000_deep_js_nesting_does_not_crash` case is a stack probe, not a proof of the cap |

## Beyond the list, in the tree with its own proof

| capability | proof | gap |
|---|---|---|
| address-bar completion from history and bookmarks | `crates/meow-shell/tests/address_suggest.rs` (ranking, the match is what Enter loads, hostile titles), `crates/meow-shell/tests/address_accept.rs` (a page's title or URL cannot decide where a typed address goes) | one match, shown in the window title; no dropdown, no mouse, nothing spliced into the text (KNOWN_ISSUES.md) |
| bookmarks, history and start pages | `crates/meow-shell/tests/bookmarks.rs`, `crates/meow-shell/tests/start_page.rs` | generated pages, no editing |
| downloads | `crates/meow-shell/tests/downloads.rs` (saved under the data home with a status page, repeat names numbered, never overwritten) | a user's own click saves without asking (by design) |
| certificate exceptions | `crates/meow-shell/tests/certificate.rs` (`a_bad_certificate_is_a_page_with_a_way_through`, `continue_anyway_loads_that_host_for_the_rest_of_the_run`) | the exception lasts for the run, not for the profile |
| cookies, cache, redirects, proxy | `crates/meow-net/tests/cookies.rs`, `crates/meow-net/tests/http_cache.rs`, `crates/meow-net/tests/redirects.rs`, `crates/meow-net/tests/redirect_proxy.rs`, `crates/meow-net/tests/headers.rs`, `crates/meow-net/tests/hardening.rs` (chunked, gzip, caps), `crates/meow-net/tests/inflight.rs`, `crates/meow-net/tests/provider.rs` | KNOWN_ISSUES.md lists what a hop still gets wrong |
| mixed-content refusals | `crates/meow-net/tests/mixed_content.rs`, `crates/meow-shell/tests/mixed_content.rs` | a form POST from https to http is refused, stricter than browsers |
| error and status pages | `crates/meow-nav/tests/error_page.rs`, `crates/meow-shell/tests/http_error_body.rs`, `crates/meow-shell/tests/status_title.rs` | — |
| page titles, meta refresh | `crates/meow-nav/tests/page_meta.rs` | — |
| find in page (Ctrl+F) | `crates/meow-shell/tests/find_scroll.rs` (three matches cycle 1→2→3→1, wrap from above the viewport, no match `0/0`, ASCII case-insensitive, script/style skipped), `crates/meow-shell/tests/find_cap.rs` (`a_search_with_more_matches_than_the_cap_stops_at_the_cap`, `a_search_under_the_cap_is_not_cut`, `the_count_says_plus_once_the_cap_was_hit`, P2-10) and the unit tests in `crates/meow-shell/src/find.rs` (document order, repeated matches, offsets, next-below-and-wrap) | case-insensitive text matching only; `find_step()` in `src/find.rs` shares the count and scroll with Ctrl+F, but the highlight and a real Ctrl+F key press into a window are untested |
| help page (F1) | `crates/meow-shell/tests/help_page.rs` (`f1_shows_help_and_the_page_lists_every_key_and_feature`, `every_listed_key_is_handled_as_listed`) | no real F1 keypress into a window |
| settings file | `crates/meow-shell/tests/settings.rs` (`without_an_absolute_home_there_is_no_settings_file`, `the_read_is_bounded_and_takes_only_a_regular_file`, `a_search_engine_must_be_https`) | no UI to edit it |
| loading and stopping a navigation | `crates/meow-shell/tests/loading.rs` (`a_stalled_load_runs_on_a_worker_and_stopping_it_lands_nothing`, `a_landed_load_is_collected_off_the_thread_and_recorded`, `a_stopped_history_move_leaves_the_position_where_it_was`) | no drawn progress or cancel button |
| dark mode | `crates/meow-shell/tests/dark_mode.rs` (portal/`GTK_THEME`, built-in pages, Ctrl+Shift+D) | the `gdbus` portal read has no timeout (D67's "not covered"), so a portal that accepts the connection and never answers delays startup |
| screenshots (Ctrl+Shift+S) | `crates/meow-shell/tests/screenshot.rs` (UTC name, `Pictures` of the home it was given) | a real key press is untested; the headless path has no trigger |
| text selection, Tab focus order, text editing | `crates/meow-shell/tests/selection.rs`, `crates/meow-shell/tests/tab_focus.rs` (document order, Shift+Tab, Enter on a focused link), `crates/meow-shell/tests/text_editing.rs` (caret keys, Ctrl+A/X, and Tab leaving a `<textarea>`, D123) | the clipboard side of Ctrl+C/X/V needs a window (KNOWN_ISSUES.md) |
| exit path (requests in flight) | `crates/meow-shell/tests/exit_wait.rs` (nothing in flight exits at once; a live request is reported, not waited past 2 s) | — |
| storage (localStorage, per origin) | `crates/meow-js/tests/localstorage.rs`, `crates/meow-js/tests/storage_disk.rs`, `crates/meow-js/tests/storage_hardening.rs`, `crates/meow-shell/tests/storage_tabs.rs` (`two_tabs_of_one_origin_do_not_erase_each_others_keys`) | a `file://` page now owns its store by path (D118); `data:` pages still share one opaque store |
| saved session | `crates/meow-shell/tests/session.rs` (`a_saved_session_round_trips_in_order`, `a_restored_page_is_a_page_and_an_error_bodys_kind_is_what_decides`, `a_restored_image_is_shown_as_an_image_not_parsed`) | a corrupt file is dropped silently; no repair or backup |
| custom elements and DOM/URL members | `crates/meow-js/tests/custom_elements.rs`, `crates/meow-js/tests/dom_members.rs`, `crates/meow-js/tests/node_handles.rs`, `crates/meow-js/tests/url_attributes.rs`, `crates/meow-js/tests/url_spec.rs` | see KNOWN_ISSUES.md for the members still absent |
| the CLI (`meow dump`) | `crates/meow-cli/tests/dump.rs`, `crates/meow-cli/tests/encoding.rs`, `crates/meow-cli/tests/url.rs`, `crates/meow-cli/tests/bench_pages.rs` | — |
| conformance | `crates/meow-conformance/tests/conformance.rs` — 1 973 tree-construction and 6 824 tokenizer cases, expected failures pinned in `expected-failures.txt` | without the gitignored `ref/wpt` clone the gate now fails on `SKIP` unless `MEOW_ALLOW_SKIP=1` (D119) |

## Not proven on this machine

The window proof was run here (`PROVED rendered=2 … IntegratedGpu`, above) and so was the whole gate. What no
test here proves is what a frame *looks like*: every "readably" and "pixels" claim rests on the one human pass
recorded in docs/PROGRESS.md on 2026-12-10. Anything that needs a real key press into the window — Ctrl+L, F1,
Ctrl+F, Enter/Space on a focused element, the Tab order under focus, wheel scrolling, the swap between tabs —
is logic-tested only.

## Missing for daily use

Ordered by how often an ordinary website runs into it. Each names the file or issue that records it.

1. **Images other than PNG — fixed (D124).** `<img>` used to be described as PNG-only
   (`crates/meow-shell/Cargo.toml`, KNOWN_ISSUES.md); the shell now names `png`, `jpeg`, `gif` and `webp`
   explicitly and a 2x2 fixture of each lays out at its natural size.
2. **A page's own scripts are the slowest thing on big sites.** Fetching them six at a time halved `bbc.com`'s
   script phase (12.1 s → 6.4 s, `docs/findings/014-load-speed.md`), but its remaining seconds are execution
   under the 5 s page budget — a page with a heavy bundle still shows nothing for seconds.
3. **Navigation blocks the window — fixed (D94).** A navigation fetches on a worker, the title shows a loading
   state and Esc stops it (`crates/meow-shell/tests/loading.rs`).
3. **The loading state is logic-only.** Navigation fetches on a worker thread now (D94), and an Esc stop is
   tested in `crates/meow-shell/tests/loading.rs`, but there is no drawn progress or cancel button; the window
   just waits, and no real keypress proves Esc reaches the worker.
4. **One `innerHTML` (or `setText`) call can run for minutes** past the JS budget (KNOWN_ISSUES.md, J2).
5. **The address bar is not a field.** Ctrl+L and the window title, with one completion and no dropdown
   (KNOWN_ISSUES.md, D20/D87); Ctrl+V pastes one line at the end, but no caret, no click-to-focus.
6. **No tab strip**, no drawn controls of any kind: the window shows the page and the title bar, nothing else.
7. **A wheel scroll is whatever blitz-shell does.** A `target=_blank` link opens a background tab (no `window.opener`), but
   the page's own click listeners on it do not run, and a form with `target=_blank` submits in place (KNOWN_ISSUES.md).
8. **Forms need http(s)** and are missing the smaller rules listed under item 7 above; `file://` forms do nothing.
9. **A script-built deep DOM — fixed (D102, D107).** The tree is measured again after scripts, timers and events,
   and the DOM natives refuse a change past the limit (`crates/meow-shell/tests/script_depth.rs`,
   `crates/meow-js/tests/tree_depth.rs`).
10. **Find in page is logic-tested only** (`crates/meow-shell/tests/find_cap.rs`): no headless test sees Ctrl+F's
    highlight or scroll (see the table above).
11. **The conformance suite needs a gitignored clone** (`ref/wpt`); without it the gate fails (D119) unless
    `MEOW_ALLOW_SKIP=1`, and a worktree uses its main checkout's `ref/`.
8. **Forms** are missing the smaller rules listed under item 7 above; a `file://` form GETs a `file:` page but cannot POST.
9. **A script-built deep DOM is not capped** (KNOWN_ISSUES.md): markup is measured and refused, a DOM a script
   grows is not.
10. **No visible effect of Ctrl+F in a headless test.** The match cycling and scroll are proved window-free
    (`crates/meow-shell/tests/find_scroll.rs`); a real key press into the window is still not tested.
11. **The conformance suite needs a gitignored clone** (`ref/wpt`); without it the gate prints `SKIP` and the
    parser has no regression guard beyond the corpus.
9. **A corrupt session file loses every tab** — `crates/meow-shell/tests/session.rs`
   (`a_corrupt_file_is_no_session`) proves the fallback; there is no repair or backup.
10. **Find in page is capped and tested, but only at logic level** (`crates/meow-shell/tests/find_cap.rs`); no
    visible highlight or scroll in a headless test.
11. **The conformance suite needs a gitignored clone** (`ref/wpt`); without it the gate now *fails* on `SKIP`
    unless `MEOW_ALLOW_SKIP=1` (D119), so a checkout without the data cannot be green.
12. **Font matching costs one `FcFontMatch` per shaped block** on first load: `medium.html`'s first resolve
    was 513 ms, 97.4 % of it Parley text construction (`docs/findings/009-first-load.md`, KNOWN_ISSUES.md).

## Before an "alpha 1" tag

Nothing tags a release yet but the milestones (`git tag` shows `m1`, `m2`); `scripts/release.sh` builds the
single-user tarball (docs/INSTALL.md). What a tag would need:

1. Re-run the window proof and the human steps for M3-M6 (type, click, scroll, tabs, form, a script changing the
   page) and record them in docs/PROGRESS.md; today only M2's is there.
2. Keep the doc references true: `scripts/check_doc_tests.sh` (run by the gate) fails when docs/MILESTONES.md or
   this file names a test file that does not exist; the M3/M5 names were corrected to `meow-nav --test history`,
   `meow-shell --test navigation` and `--test post_forms`.
   page) and record them in docs/PROGRESS.md; today only M2's is there. These need the owner at a keyboard.
2. Keep `bash scripts/docs_check.sh` green: it is wired into `scripts/gate.sh` and fails on any named test file
   or backticked test function that is no longer on the tree. The M3/M5 names in docs/MILESTONES.md and the
   stale lines in docs/KNOWN_ISSUES.md were corrected in this refresh.
3. Decide whether `scripts/gate.sh --perf` has to pass on the tagged tree (M8's exit criterion), and re-record
   `bench/baseline.json` if the parser or loader changed since it was taken.
4. Vendor or document `ref/wpt` so the conformance step stops failing the gate on `SKIP` (D119).
