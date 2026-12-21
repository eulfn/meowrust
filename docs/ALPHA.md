# Alpha: what it means, where it stands, what is left

Checked against `origin/staging` at `1735b27` (2026-12-15). Every status below names a file or a test
function that exists in this tree; `bash scripts/docs_check.sh` extracts every `crates/*/tests/*.rs` path and
every backticked test-function name from this file and fails the gate if one of them is gone. Where a claim
had no test, it says so.

Superseded status text (the `fef01ea` refresh paragraph, the old M3-M8 rows, the earlier checklist
rows and the older missing-items block) is kept verbatim in docs/archive/ALPHA-history.md.

"Window-free" means the test drives the shell's logic (`Navigator`, `LinkNav`, `PageDoc`, `Tabs`, `UrlEntry`)
with no compositor. The headless window proof *is* runnable on this machine (Intel Iris Xe, Vulkan) and was
run for this refresh — `bash scripts/headless_window.sh` prints
`PROVED rendered=2 adapter='adapter: Intel(R) Iris(R) Xe Graphics (TGL GT2) Vulkan IntegratedGpu'` — but that
proves that a window opens and draws two frames, not what those frames look like. Statuses: **done** = a test
proves the behaviour at the level stated, **partial** = works with a named gap, **no proof** = the code exists
and nothing tests it.

## What "alpha" means

The owner's definition (docs/archive/HANDOFF-history.md, "Alpha = all of these work on ordinary websites"): type a URL and load
it (http/https); render HTML + CSS readably; click links; back/forward/reload; scroll; several tabs; text input
and simple forms; basic JavaScript; does not crash on bad pages. "Each item gets a test or a scripted check
before it counts." The milestones M2-M7 delivered these items and M8 is the performance pass; their exit
criteria are kept in docs/archive/MILESTONES-history.md.

## Milestone exit criteria (M0-M8)

| milestone | exit criteria (docs/archive/MILESTONES-history.md) | state on staging |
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
Human steps: M2's is recorded in docs/archive/PROGRESS-history.md. The human steps the milestones asked for in M3-M6 are still
**not recorded** there; the window-free tests cover the same logic, not the same keys.

## Alpha feature checklist

| # | feature | status | proof | gap |
|---|---|---|---|---|
| 1 | type a URL, load http/https | **done** (logic) | `crates/meow-nav/tests/history.rs` (`entry_table`, `entry_rejections`); `crates/meow-nav/tests/properties.rs` (parse_entry never panics, an http URL round-trips); `crates/meow-shell/tests/navigation.rs` (`entry_loads_and_pushes_history`, `a_failed_load_is_an_error_page_and_not_in_history`, `a_redirected_page_bases_links_history_and_its_url_on_the_final_url`); `crates/meow-net/tests/it/net.rs`, `crates/meow-net/tests/it/http_cache.rs`, `crates/meow-net/tests/it/redirects.rs`; `crates/meow-cli/tests/url.rs` | the address bar is a plain drawn field with click-to-focus and its one completion in the title (KNOWN_ISSUES.md, D20, D445); a navigation now fetches on a worker thread (D94), so a slow server no longer freezes the window — `crates/meow-shell/tests/loading.rs` (`a_stalled_load_runs_on_a_worker_and_stopping_it_lands_nothing`, `a_stopped_history_move_leaves_the_position_where_it_was`) — with a thin drawn loading bar (D357) and a stop button in the address row (D453), and `scripts/headless_input.sh` pressing Ctrl+L, typing an address onto the page's own and Enter through the window and checking the URL and title it loads (D492) |
| 2 | render HTML + CSS readably | **partial** | `crates/meow-shell/tests/subresources.rs` (`linked_stylesheet_and_image_load_and_apply`); `crates/meow-css-smoke/tests/layout.rs` (`layout_matches_the_hand_derived_boxes`); `crates/meow-shell/tests/pixels.rs` (`the_css_colours_land_where_layout_put_them`: a 320x200 frame through the screenshot painter, exact RGBA inside two blocks' content boxes, on a 4px border, in the gap between them and at a body corner); `crates/meow-shell/tests/window_path.rs`; `scripts/headless_window.sh` (run for this refresh) | "readably" is still a human judgement of *text*: the pixel test samples solid CSS colours away from anti-aliased edges, so glyph rasterisation and fallback faces are untested; `<img>` decodes PNG, JPEG, GIF and WebP (`crates/meow-shell/Cargo.toml` names the `image` crate's four decoders) |
| 3 | click links | **done** (logic) | `crates/meow-shell/tests/interaction.rs` (`a_click_queues_the_resolved_url_and_wakes_the_loop`, `a_fragment_link_scrolls_and_does_not_navigate`, `go_refuses_unsupported_schemes_and_http_to_file_without_a_request`, `two_fast_clicks_keep_only_the_last`); `crates/meow-shell/tests/tabs_forms.rs` (`a_link_resolves_for_a_background_tab`, `a_target_blank_link_opens_a_background_tab_and_leaves_this_one`, `a_target_blank_link_runs_its_listener_and_only_an_unprevented_click_opens_a_tab`); `crates/meow-shell/tests/js_events.rs` (`enter_on_a_target_blank_link_reaches_the_page_and_still_opens_a_tab`, `a_pointer_press_on_a_target_blank_link_reaches_the_page_first`, `a_prevented_target_blank_click_queues_no_tab`, `a_prevented_pointer_press_queues_no_tab`) | a real click in a window is untested headless (KNOWN_ISSUES.md); a `target=_blank` link runs the page's click before its background tab opens, and a prevented click adds no tab |
| 4 | back / forward / reload | **done** (logic) | `crates/meow-nav/tests/history.rs` (`back_forward_reload_and_ends`, `push_after_back_truncates_forward`); `crates/meow-shell/tests/navigation.rs` (`an_entry_after_back_drops_forward`, `alt_home_f5_and_escape_map_to_the_right_actions`, `mouse_side_buttons_map_to_history_actions`), and `history.rs` again for `Reached::Post` (a POST target is not re-sent); `crates/meow-shell/tests/js_events.rs` (`assigning_location_navigates`, `location_replace_reload_and_document_location_navigate`) | key presses into a window untested |
| 5 | scroll | **done** (logic) | `crates/meow-shell/tests/interaction.rs` (`keys_map_to_scrolls`, `scrolls_move_and_clamp_the_viewport`); `crates/meow-shell/tests/js_events.rs` (`a_scripts_scroll_into_view_reaches_the_shell`, `window_scroll_to_and_by_move_the_viewport_and_fire_one_event_per_move`, `a_scrolling_loop_costs_one_move_and_one_event`, `scrolls_in_one_tick_coalesce_to_the_last_request`, `window_scroll_aliases_scroll_to`, `scroll_y_and_page_y_offset_read_the_shells_offset`) | no real key or wheel event in a headless window |
| 6 | tabs | **partial** | `crates/meow-shell/tests/tabs_forms.rs` (`tabs_open_switch_and_close`, `each_tab_has_its_own_history`, `tab_keys`); `crates/meow-shell/tests/session.rs` (`a_saved_session_round_trips_in_order`, `a_corrupt_file_is_no_session`, `a_restored_text_body_stays_text_and_the_markup_in_it_stays_inert`, `a_clean_session_reopens_its_tabs_in_order`, `a_newer_crash_report_reopens_none_and_says_so`, `a_non_owner_reopens_none`, `a_saved_list_past_the_tab_cap_reopens_whole`) | a drawn strip with click-to-switch (D358, `crates/meow-shell/tests/tab_strip.rs`) that covers the top of the page and has no close buttons; the swap path runs only in a real window |
| 6 | tabs | **partial** | `crates/meow-shell/tests/tabs_forms.rs` (`tabs_open_switch_and_close`, `each_tab_has_its_own_history`, `tab_keys`); `crates/meow-shell/tests/session.rs` (`a_saved_session_round_trips_in_order`, `a_corrupt_file_is_no_session`, `a_restored_text_body_stays_text_and_the_markup_in_it_stays_inert`) | the drawn strip switches, closes and reorders tabs (`crates/meow-shell/tests/tab_strip.rs`, `crates/meow-shell/tests/tab_strip_buttons.rs`); the window event path and reopen at launch still lack headless coverage |
| 7 | text input and simple forms | **done** (logic) | `crates/meow-shell/tests/form_controls.rs` (`a_post_carries_every_successful_control`, `the_clicked_submit_control_is_the_one_sent`, `a_control_that_names_the_form_from_outside_is_sent_in_tree_order`, `blitz_toggles_checkboxes_and_radios`, `a_form_reset_restores_every_control_from_its_markup_default`, `a_prevented_reset_leaves_every_control_alone`); `crates/meow-js/tests/dom_members.rs` (`matches_and_closest`); `crates/meow-shell/tests/post_forms.rs` | forms need http(s), and the smaller rules in KNOWN_ISSUES.md are still missing; a real keypress is untested |
| 4 | back / forward / reload | **done** (logic) | `crates/meow-nav/tests/history.rs` (`back_forward_reload_and_ends`, `push_after_back_truncates_forward`); `crates/meow-shell/tests/navigation.rs` (`an_entry_after_back_drops_forward`, `alt_home_f5_and_escape_map_to_the_right_actions`, `mouse_side_buttons_map_to_history_actions`), and `history.rs` again for `Reached::Post` (a POST target is not re-sent); `crates/meow-shell/tests/js_events.rs` (`assigning_location_navigates`, `location_replace_reload_and_document_location_navigate`) | Alt+Home, F5 and a back key into a window untested (D492 presses the keys the probe sends) |
| 5 | scroll | **done** (logic) | `crates/meow-shell/tests/interaction.rs` (`keys_map_to_scrolls`, `scrolls_move_and_clamp_the_viewport`); `crates/meow-shell/tests/js_events.rs` (`a_scripts_scroll_into_view_reaches_the_shell`, `window_scroll_to_and_by_move_the_viewport_and_fire_one_event_per_move`, `a_scrolling_loop_costs_one_move_and_one_event`, `scrolls_in_one_tick_coalesce_to_the_last_request`, `window_scroll_aliases_scroll_to`, `scroll_y_and_page_y_offset_read_the_shells_offset`) | `scripts/headless_input.sh` sends a real wheel and a PageDown through the window (D492); the painted scroll position is untested |
| 6 | tabs | **partial** | `crates/meow-shell/tests/tabs_forms.rs` (`tabs_open_switch_and_close`, `each_tab_has_its_own_history`, `tab_keys`); `crates/meow-shell/tests/session.rs` (`a_saved_session_round_trips_in_order`, `a_corrupt_file_is_no_session`, `a_restored_text_body_stays_text_and_the_markup_in_it_stays_inert`) | a drawn strip with click-to-switch (D358, `crates/meow-shell/tests/tab_strip.rs`) that covers the top of the page and has no close buttons; the swap path runs only in a real window, and the reopen at launch is `main.rs`'s own code with no test |
| 7 | text input and simple forms | **done** (logic) | `crates/meow-shell/tests/form_controls.rs` (`a_post_carries_every_successful_control`, `the_clicked_submit_control_is_the_one_sent`, `a_control_that_names_the_form_from_outside_is_sent_in_tree_order`, `blitz_toggles_checkboxes_and_radios`, `a_form_reset_restores_every_control_from_its_markup_default`, `a_prevented_reset_leaves_every_control_alone`); `crates/meow-js/tests/dom_members.rs` (`matches_and_closest`); `crates/meow-shell/tests/post_forms.rs` | forms need http(s), and the smaller rules in KNOWN_ISSUES.md are still missing; `scripts/headless_input.sh` types into a focused `<input>` through the window (D492) |
| 8 | basic JavaScript | **done** (with limits) | `crates/meow-js/tests/` (`dom.rs`, `events.rs`, `fetch.rs`, `localstorage.rs`, `budgets.rs`, `storage_disk.rs`, `storage_hardening.rs`, `script_fetch.rs`, `compat_globals.rs`, `compat_interfaces.rs`, `url_and_media.rs`, `custom_elements.rs` (`define_upgrades_existing_and_later_elements_and_resolves_when_defined`), `dom_members.rs` (`prepend_append_before_after_replace_and_remove`, `matches_and_closest`), `node_handles.rs`, `page_refill.rs`, `tree_depth.rs`, `url_attributes.rs`, `url_spec.rs`); `crates/meow-shell/tests/js_events.rs` (`a_click_listener_changes_the_page`, `the_500ms_timer_fires_on_tick_not_before`, `prevent_default_on_a_link_stops_navigation`); `crates/meow-shell/tests/js_fetch.rs`; `crates/meow-js/tests/modules.rs` (`imports_load_relative_to_the_importing_module`, `import_maps_resolve_exact_prefix_and_scoped_specifiers`) | a DOM subset (list in KNOWN_ISSUES.md); modules from the page's own origin only (D372), one inline import map before the first module, `indexedDB` saved per site (D375, D378), `window.open` only as a background tab from the user's click (D362); one `innerHTML` call can run past the budget (KNOWN_ISSUES.md, J2) |
| 9 | does not crash on bad pages | **partial** | `crates/meow-shell/tests/bad_pages.rs`, `crates/meow-corpus/tests/` (`corpus.rs`, `js_corpus.rs`, and `fuzz_pages.rs` — `hostile_pages_do_not_crash_the_page_pipeline`, a seeded generative hunt of 12 pages per gate run, `MEOW_FUZZ_CASES`/`MEOW_FUZZ_SEED` for longer runs, each page parsed, scripted, laid out and ticked in a child process with a deadline and a memory ceiling), `crates/meow-conformance/tests/conformance.rs`; `crates/meow-shell/tests/script_depth.rs` (`a_script_built_tree_is_held_to_the_markup_depth_limit`, `a_timer_built_tree_is_refused_before_the_next_style_pass`, `the_refusal_swapped_in_keeps_the_pages_base_and_viewport`) | deep *markup* and a script-built deep DOM are both capped now (D102); one `innerHTML` call can still stall, and the corpus's `j5_script_built_nesting_past_the_depth_limit_is_refused` case proves the cap while `j5_js_built_nesting_under_the_stack_limit_survives` keeps the stack probe |

## Beyond the list, in the tree with its own proof

| capability | proof | gap |
|---|---|---|
| address-bar completion from history and bookmarks | `crates/meow-shell/tests/address_suggest.rs` (ranking, the match is what Enter loads, hostile titles), `crates/meow-shell/tests/address_accept.rs` (a page's title or URL cannot decide where a typed address goes) | one match, shown in the window title; no dropdown, no mouse, nothing spliced into the text (KNOWN_ISSUES.md) |
| bookmarks, history and start pages | `crates/meow-shell/tests/bookmarks.rs`, `crates/meow-shell/tests/start_page.rs` | generated pages, no editing |
| downloads | `crates/meow-shell/tests/downloads.rs` (saved under the data home with a status page, repeat names numbered, never overwritten) | a user's own click saves without asking (by design) |
| certificate exceptions | `crates/meow-shell/tests/certificate.rs` (`a_bad_certificate_is_a_page_with_a_way_through`, `continue_anyway_loads_that_host_for_the_rest_of_the_run`) | the exception lasts for the run, not for the profile |
| cookies, cache, redirects, proxy | `crates/meow-net/tests/it/cookies.rs`, `crates/meow-net/tests/it/http_cache.rs`, `crates/meow-net/tests/it/redirects.rs`, `crates/meow-net/tests/redirect_proxy.rs`, `crates/meow-net/tests/it/headers.rs`, `crates/meow-net/tests/it/referrer.rs` (each `Referrer-Policy`'s next-hop `Referer`, the last known header token, the POST rule), `crates/meow-net/tests/it/hardening.rs` (chunked, gzip, caps), `crates/meow-net/tests/inflight.rs`, `crates/meow-net/tests/it/provider.rs` | KNOWN_ISSUES.md lists what a hop still gets wrong |
| mixed-content refusals | `crates/meow-net/tests/it/mixed_content.rs`, `crates/meow-shell/tests/mixed_content.rs` | a form POST from https to http is refused, stricter than browsers |
| error and status pages | `crates/meow-nav/tests/error_page.rs`, `crates/meow-shell/tests/http_error_body.rs`, `crates/meow-shell/tests/status_title.rs` | — |
| page titles, meta refresh | `crates/meow-nav/tests/page_meta.rs` | — |
| find in page (Ctrl+F) | `crates/meow-shell/tests/find_scroll.rs` (three matches cycle 1→2→3→1, wrap from above the viewport, no match `0/0`, script/style skipped), `crates/meow-shell/tests/find_case.rs` (`ångström` finds `ÅNGSTRÖM` at its original offset, `ÄRGER` finds `ärger`, ASCII offsets unchanged, a non-ASCII miss is empty), `crates/meow-shell/tests/find_cap.rs` (`a_search_with_more_matches_than_the_cap_stops_at_the_cap`, `a_search_under_the_cap_is_not_cut`, `the_count_says_plus_once_the_cap_was_hit`, P2-10), `crates/meow-shell/tests/find_step.rs` (the count `1/3`…`3/3`, both wraps, the `0/0` miss, the scroll that reaches a match's laid-out position, and `10000+` past the cap) and the unit tests in `crates/meow-shell/src/find.rs` (document order, repeated matches, offsets, next-below-and-wrap), and `crates/meow-shell/tests/find_highlight.rs` (each Enter selects its match with the page's own case, matches on one line cycle, collapsed white space, a non-ASCII match, a miss clears it) | case-insensitive text matching only (Unicode when either side is non-ASCII); `find_after()` in `src/find.rs` is the step Ctrl+F plays and `select_match()` its highlight, both pinned window-free, but the painted selection is untested; `scripts/headless_input.sh` presses Ctrl+F, types `meow` and Enter and checks the count (D492) |
| help page (F1) | `crates/meow-shell/tests/help_page.rs` (`f1_shows_help_and_the_page_lists_every_key_and_feature`, `every_listed_key_is_handled_as_listed`) | `scripts/headless_input.sh` presses F1 and checks the help page's title (D492); its look on a real screen is unrecorded |
| settings file | `crates/meow-shell/tests/settings.rs` (`without_an_absolute_home_there_is_no_settings_file`, `the_read_is_bounded_and_takes_only_a_regular_file`, `a_search_engine_must_be_https`) | no UI to edit it |
| loading and stopping a navigation | `crates/meow-shell/tests/loading.rs` (`a_stalled_load_runs_on_a_worker_and_stopping_it_lands_nothing`, `a_landed_load_is_collected_off_the_thread_and_recorded`, `a_stopped_history_move_leaves_the_position_where_it_was`) | a drawn loading bar (D357, `crates/meow-shell/tests/chrome.rs`) and a stop button (D453, `crates/meow-shell/tests/stop_button.rs`) |
| dark mode | `crates/meow-shell/tests/dark_mode.rs` (portal/`GTK_THEME`, built-in pages, Ctrl+Shift+D, a hanging `gdbus` stub) | a portal that accepts the connection and never answers is killed at 300 ms (D152) and treated as no portal: `GTK_THEME` then light |
| screenshots (Ctrl+Shift+S) | `crates/meow-shell/tests/screenshot.rs` (UTC name, `Pictures` of the home it was given) | a real key press is untested; the headless path has no trigger |
| text selection, Tab focus order, text editing | `crates/meow-shell/tests/selection.rs`, `crates/meow-shell/tests/tab_focus.rs` (document order, Shift+Tab, Enter on a focused link), `crates/meow-shell/tests/text_editing.rs` (caret keys, Ctrl+A/X, and Tab leaving a `<textarea>`, D123) | the clipboard side of Ctrl+C/X/V needs a window (KNOWN_ISSUES.md) |
| exit path (requests in flight) | `crates/meow-shell/tests/exit_wait.rs` (nothing in flight exits at once; a live request is reported, not waited past 2 s) | — |
| storage (localStorage, per origin) | `crates/meow-js/tests/localstorage.rs`, `crates/meow-js/tests/storage_disk.rs`, `crates/meow-js/tests/storage_hardening.rs`, `crates/meow-shell/tests/storage_tabs.rs` (`two_tabs_of_one_origin_do_not_erase_each_others_keys`) | a `file://` page now owns its store by path (D118); a `data:` page has an opaque origin and an in-memory store only — no file, no sharing (D304) |
| saved session | `crates/meow-shell/tests/session.rs` (`a_saved_session_round_trips_in_order`, `a_restored_page_is_a_page_and_an_error_bodys_kind_is_what_decides`, `a_restored_image_is_shown_as_an_image_not_parsed`) | a corrupt file is dropped silently; no repair or backup |
| custom elements and DOM/URL members | `crates/meow-js/tests/custom_elements.rs`, `crates/meow-js/tests/dom_members.rs`, `crates/meow-js/tests/node_handles.rs`, `crates/meow-js/tests/url_attributes.rs`, `crates/meow-js/tests/url_spec.rs` | see KNOWN_ISSUES.md for the members still absent |
| the CLI (`meow dump`) | `crates/meow-cli/tests/dump.rs`, `crates/meow-cli/tests/encoding.rs`, `crates/meow-cli/tests/url.rs`, `crates/meow-cli/tests/bench_pages.rs` | — |
| conformance | `crates/meow-conformance/tests/conformance.rs` — 1 973 tree-construction and 6 824 tokenizer cases, expected failures pinned in `expected-failures.txt` | without the gitignored `ref/wpt` clone the gate now fails on `SKIP` unless `MEOW_ALLOW_SKIP=1` (D119) |

## Not proven on this machine

The window proof was run here (`PROVED rendered=2 … IntegratedGpu`, above) and so was the whole gate. A
frame's solid colours are now compared pixel by pixel (`crates/meow-shell/tests/pixels.rs`, ALPHA item 2),
but what no test here proves is text *readability*: glyph rasterisation, anti-aliasing and the fallback
faces are a human judgement, recorded once in docs/archive/PROGRESS-history.md on 2026-12-10. Anything
that needs a real key press into the window — Ctrl+L, F1,
Ctrl+F, Enter/Space on a focused element, the Tab order under focus, wheel scrolling, the swap between tabs —
is logic-tested only.

## Missing for daily use

Ordered by how often an ordinary website runs into it. Each names the file or issue that records it.

1. **Heavy pages are slow to finish.** The window paints the markup first (F019) and fetches the scripts six at
   a time off its thread, so it keeps taking keys meanwhile (`crates/meow-shell/tests/script_prefetch.rs`), and
   the scripts now run in 50 ms slices, one slice a turn, with a paint and input between turns (D442,
   `crates/meow-shell/tests/script_slices.rs`). Sliced loads have a separate 30 s execution allowance
   (D495), with a 2 s interrupt per script. The BBC News survey measured about 5 s of script execution
   before this change (`docs/findings/014-load-speed.md`).
2. **One `setText` call cannot be interrupted** by the JS budget (KNOWN_ISSUES.md, J2); an `innerHTML` call now
   stops at the budget and leaves its element untouched (D443, `crates/meow-js/tests/inner_html_budget.rs`), and its
   parse is linear (`crates/meow-shell/tests/inner_html_scale.rs`).
3. **The loading state is a thin bar and a stop button.** Navigation fetches on a worker, and Esc or the ×
   at the right end of the address row stops it (`crates/meow-shell/tests/loading.rs`, D453,
   `crates/meow-shell/tests/stop_button.rs`); a blue bar along the top grows while the active tab loads
   (D357, `crates/meow-shell/tests/chrome.rs`). The look of both on a real screen has not been checked.
4. **The address bar suggests from local history and bookmarks.** Ctrl+L or a click focuses the drawn field.
   Drag or Shift-select to mark text, or double-click to select a word. Ctrl+C, Ctrl+X and Ctrl+V use that
   selection. The dropdown shows up to six matches. Up and Down move the highlight, Enter opens the
   highlighted match or the typed text, and clicking a match opens it directly (D496,
   `crates/meow-shell/tests/address_dropdown.rs`). The look on a real screen has not been checked.
5. **The tab strip is plain.** With two or more tabs, their titles are drawn in a strip along the top and the
   page starts under it; a click switches (D358), each tab has a close button, a new-tab button follows the
   last tab, and a middle click closes a tab (D444, `crates/meow-shell/tests/tab_strip_buttons.rs`). Dragging past half a slot moves the
   tab, and dropping it in the strip selects it. The strip’s look on a real screen has not been checked.
6. **Smooth scrolling is the shell's**: the scroll keys, a script's `scrollTo`/`scrollBy`/`scrollIntoView` with
   `behavior: 'smooth'`, a fragment navigation, a clicked `#fragment` link and a wheel turned in lines glide on
   the loop's frame clock, for the page and for an element's own scroll box (D511, D513, D517, D534,
   `crates/meow-shell/tests/smooth_scroll.rs`, `crates/meow-shell/tests/box_scroll.rs`). The page hears a wheel as
   a `wheel` it can cancel before anything moves (`crates/meow-shell/tests/wheel_event.rs`,
   `crates/meow-shell/tests/wheel_scroll.rs`); a wheel in pixels stays immediate (KNOWN_ISSUES.md).
   `scripts/headless_input.sh` sends winit's own pointer, wheel and key events through the window under a
   headless weston — a wheel and a PageDown that scroll, keys into a focused `<input>`, Ctrl+F with `meow` and
   Enter, Esc and F1, then Ctrl+L, an address typed onto the page's own and Enter — and fails unless every
   line says what its step must have done (D492, D452); it is run where weston and a GPU are, not in the gate.
7. **Forms**: a file input asks the desktop's file chooser for its files, or for a typed path in the address field
   when there is none (D451, `crates/meow-shell/tests/file_picker.rs`); the real dialog is checked by hand, not
   headless. A `put`, `delete` or unknown `method` is sent as GET, as a browser does, and `method=dialog`
   navigates nowhere (D450, `crates/meow-shell/tests/form_methods.rs`).
8. **Find in page is logic-tested only** (`crates/meow-shell/tests/find_highlight.rs`): each match is selected,
   but the painted highlight is untested headless; Ctrl+F itself is pressed there (D492).
9. **The conformance suite needs a gitignored clone** (`ref/wpt`, `ref/html5lib-tests`): the gate fetches the
   pinned commits itself when they are missing (D512, `scripts/fetch-conformance-ref.sh`), and fails with a clear
   line when it is offline, unless `MEOW_ALLOW_SKIP=1` (D119); a worktree uses its main checkout's `ref/`.

Fixed since the list was first written: non-PNG images (D124), a navigation blocking the window (D94), a
script-built deep DOM (D102, D107), one fontconfig match per shaped block on first load (the vendored
fontique fallback-cache fix, `vendor/fontique/VENDORED.md`).

## Before an "alpha 1" tag

Nothing tags a release yet but the milestones (`git tag` shows `m1`, `m2`); `scripts/release.sh` builds the
single-user tarball (docs/INSTALL.md). What a tag would need:

1. Re-run the window proof and the human steps for M3-M6 (type, click, scroll, tabs, form, a script changing the
   page) and record them; today only M2's is recorded (docs/archive/PROGRESS-history.md).
2. Keep the doc references true: the gate's DOCS step (`scripts/docs_check.sh`, `scripts/check_doc_tests.sh`)
   fails on any test file or backticked test function this file names that is no longer on the tree.
3. Decide whether `scripts/gate.sh --perf` has to pass on the tagged tree (M8's exit criterion), with a
   `bench/baseline.json` recorded on the tagged tree.
4. ~~Vendor or document `ref/wpt` so the conformance step stops failing the gate on `SKIP` (D119).~~ Done
   (D512): the gate runs `scripts/fetch-conformance-ref.sh` when the data is missing, so a fresh checkout with
   network access is green; offline it fails with a line that names the script and `MEOW_ALLOW_SKIP=1`.
