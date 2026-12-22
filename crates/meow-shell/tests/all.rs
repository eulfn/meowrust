//! meow-shell's integration tests, in one program: `cargo test --workspace --test shell -- <file>::`. Each module is a file
//! beside this one, and the gate runs each in a process of its own, so a test may still set what is process-wide.
//! The list is written by `scripts/test_modules.sh`: add a file, run it, commit both.

// Each file brings its own `mod common;`, as it did when it was a program.
#![allow(clippy::duplicate_mod)]

#[path = "activate.rs"]
mod activate;
#[path = "address_accept.rs"]
mod address_accept;
#[path = "address_caret.rs"]
mod address_caret;
#[path = "address_copy.rs"]
mod address_copy;
#[path = "address_dropdown.rs"]
mod address_dropdown;
#[path = "address_field.rs"]
mod address_field;
#[path = "address_paste.rs"]
mod address_paste;
#[path = "address_select.rs"]
mod address_select;
#[path = "address_suggest.rs"]
mod address_suggest;
#[path = "bad_pages.rs"]
mod bad_pages;
#[path = "base_url.rs"]
mod base_url;
#[path = "bookmarks.rs"]
mod bookmarks;
#[path = "box_scroll.rs"]
mod box_scroll;
#[path = "certificate.rs"]
mod certificate;
#[path = "chrome.rs"]
mod chrome;
#[path = "computed_style.rs"]
mod computed_style;
#[path = "crash_report.rs"]
mod crash_report;
#[path = "csp.rs"]
mod csp;
#[path = "dark_mode.rs"]
mod dark_mode;
#[path = "data_urls.rs"]
mod data_urls;
#[path = "deep_pages.rs"]
mod deep_pages;
#[path = "depth_abort.rs"]
mod depth_abort;
#[path = "depth_html5lib.rs"]
mod depth_html5lib;
#[path = "depth_reconstruction.rs"]
mod depth_reconstruction;
#[path = "depth_scan.rs"]
mod depth_scan;
#[path = "document_cookie_jar.rs"]
mod document_cookie_jar;
#[path = "document_meta.rs"]
mod document_meta;
#[path = "downloads.rs"]
mod downloads;
#[path = "element_from_point.rs"]
mod element_from_point;
#[path = "element_geometry.rs"]
mod element_geometry;
#[path = "exit_wait.rs"]
mod exit_wait;
#[path = "failure_paths.rs"]
mod failure_paths;
#[path = "file_fields.rs"]
mod file_fields;
#[path = "file_forms.rs"]
mod file_forms;
#[path = "file_picker.rs"]
mod file_picker;
#[path = "find_cap.rs"]
mod find_cap;
#[path = "find_case.rs"]
mod find_case;
#[path = "find_highlight.rs"]
mod find_highlight;
#[path = "find_paint.rs"]
mod find_paint;
#[path = "find_scroll.rs"]
mod find_scroll;
#[path = "find_step.rs"]
mod find_step;
#[path = "font_ctx.rs"]
mod font_ctx;
#[path = "form_controls.rs"]
mod form_controls;
#[path = "form_methods.rs"]
mod form_methods;
#[path = "form_snapshot_cost.rs"]
mod form_snapshot_cost;
#[path = "fuzz_build.rs"]
mod fuzz_build;
#[path = "gpu_drivers.rs"]
mod gpu_drivers;
#[path = "help_page.rs"]
mod help_page;
#[path = "hidden.rs"]
mod hidden;
#[path = "hsts.rs"]
mod hsts;
#[path = "http_error_body.rs"]
mod http_error_body;
#[path = "image_docs.rs"]
mod image_docs;
#[path = "image_formats.rs"]
mod image_formats;
#[path = "image_request_kind.rs"]
mod image_request_kind;
#[path = "inner_html_scale.rs"]
mod inner_html_scale;
#[path = "input_probe.rs"]
mod input_probe;
#[path = "interaction.rs"]
mod interaction;
#[path = "js.rs"]
mod js;
#[path = "js_entry_points.rs"]
mod js_entry_points;
#[path = "js_events.rs"]
mod js_events;
#[path = "js_fetch.rs"]
mod js_fetch;
#[path = "loading.rs"]
mod loading;
#[path = "local_target.rs"]
mod local_target;
#[path = "mixed_content.rs"]
mod mixed_content;
#[path = "mouse_move.rs"]
mod mouse_move;
#[path = "mouse_over.rs"]
mod mouse_over;
#[path = "navigation.rs"]
mod navigation;
#[path = "noscript.rs"]
mod noscript;
#[path = "origin_invariants.rs"]
mod origin_invariants;
#[path = "pixels.rs"]
mod pixels;
#[path = "pointer_events.rs"]
mod pointer_events;
#[path = "post_forms.rs"]
mod post_forms;
#[path = "present_outcome.rs"]
mod present_outcome;
#[path = "probe_b8_optgroup.rs"]
mod probe_b8_optgroup;
#[path = "probe_b9_select_scope.rs"]
mod probe_b9_select_scope;
#[path = "referrer_policy.rs"]
mod referrer_policy;
#[path = "resize_event.rs"]
mod resize_event;
#[path = "samesite.rs"]
mod samesite;
#[path = "screenshot.rs"]
mod screenshot;
#[path = "script_depth.rs"]
mod script_depth;
#[path = "script_prefetch.rs"]
mod script_prefetch;
#[path = "script_slices.rs"]
mod script_slices;
#[path = "scroll_events.rs"]
mod scroll_events;
#[path = "secure_context.rs"]
mod secure_context;
#[path = "selection.rs"]
mod selection;
#[path = "session.rs"]
mod session;
#[path = "settings.rs"]
mod settings;
#[path = "smooth_scroll.rs"]
mod smooth_scroll;
#[path = "start_page.rs"]
mod start_page;
#[path = "start_search.rs"]
mod start_search;
#[path = "status_title.rs"]
mod status_title;
#[path = "stop_button.rs"]
mod stop_button;
#[path = "storage_tabs.rs"]
mod storage_tabs;
#[path = "subresource_urls.rs"]
mod subresource_urls;
#[path = "subresources.rs"]
mod subresources;
#[path = "subtle_digest.rs"]
mod subtle_digest;
#[path = "tab_focus.rs"]
mod tab_focus;
#[path = "tab_strip.rs"]
mod tab_strip;
#[path = "tab_strip_buttons.rs"]
mod tab_strip_buttons;
#[path = "tabs_forms.rs"]
mod tabs_forms;
#[path = "text_editing.rs"]
mod text_editing;
#[path = "top_level.rs"]
mod top_level;
#[path = "userinfo_auth.rs"]
mod userinfo_auth;
#[path = "view_source.rs"]
mod view_source;
#[path = "visibility_events.rs"]
mod visibility_events;
#[path = "wheel_event.rs"]
mod wheel_event;
#[path = "wheel_scroll.rs"]
mod wheel_scroll;
#[path = "window_open.rs"]
mod window_open;
#[path = "window_path.rs"]
mod window_path;
