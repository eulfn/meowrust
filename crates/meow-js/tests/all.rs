//! meow-js's integration tests, in one program: `cargo test --workspace --test js -- <file>::`. Each module is a file
//! beside this one, and the gate runs each in a process of its own, so a test may still set what is process-wide.
//! The list is written by `scripts/test_modules.sh`: add a file, run it, commit both.

// Each file brings its own `mod common;`, as it did when it was a program.
#![allow(clippy::duplicate_mod)]

#[path = "abort.rs"]
mod abort;
#[path = "base64_crypto.rs"]
mod base64_crypto;
#[path = "beacon.rs"]
mod beacon;
#[path = "binary.rs"]
mod binary;
#[path = "binary_responses.rs"]
mod binary_responses;
#[path = "box_scroll_queue.rs"]
mod box_scroll_queue;
#[path = "budgets.rs"]
mod budgets;
#[path = "canvas.rs"]
mod canvas;
#[path = "canvas_text.rs"]
mod canvas_text;
#[path = "classlist.rs"]
mod classlist;
#[path = "comments.rs"]
mod comments;
#[path = "compat_globals.rs"]
mod compat_globals;
#[path = "compat_interfaces.rs"]
mod compat_interfaces;
#[path = "computed_style.rs"]
mod computed_style;
#[path = "console.rs"]
mod console;
#[path = "cors.rs"]
mod cors;
#[path = "create_event.rs"]
mod create_event;
#[path = "css_escape.rs"]
mod css_escape;
#[path = "custom_elements.rs"]
mod custom_elements;
#[path = "data_module_script.rs"]
mod data_module_script;
#[path = "data_modules.rs"]
mod data_modules;
#[path = "dialogs.rs"]
mod dialogs;
#[path = "document_collections.rs"]
mod document_collections;
#[path = "document_cookie.rs"]
mod document_cookie;
#[path = "document_fragment.rs"]
mod document_fragment;
#[path = "document_metadata.rs"]
mod document_metadata;
#[path = "document_write.rs"]
mod document_write;
#[path = "dom.rs"]
mod dom;
#[path = "dom_members.rs"]
mod dom_members;
#[path = "dom_mutators.rs"]
mod dom_mutators;
#[path = "domparser.rs"]
mod domparser;
#[path = "element_attributes.rs"]
mod element_attributes;
#[path = "encoding.rs"]
mod encoding;
#[path = "eval_policy.rs"]
mod eval_policy;
#[path = "event_constructors.rs"]
mod event_constructors;
#[path = "event_phases.rs"]
mod event_phases;
#[path = "events.rs"]
mod events;
#[path = "fetch.rs"]
mod fetch;
#[path = "focus_api.rs"]
mod focus_api;
#[path = "form_reflection.rs"]
mod form_reflection;
#[path = "form_state.rs"]
mod form_state;
#[path = "history_api.rs"]
mod history_api;
#[path = "images.rs"]
mod images;
#[path = "import_node.rs"]
mod import_node;
#[path = "indexeddb.rs"]
mod indexeddb;
#[path = "indexeddb_disk.rs"]
mod indexeddb_disk;
#[path = "inner_html_budget.rs"]
mod inner_html_budget;
#[path = "interfaces.rs"]
mod interfaces;
#[path = "intl.rs"]
mod intl;
#[path = "localstorage.rs"]
mod localstorage;
#[path = "media_change.rs"]
mod media_change;
#[path = "media_change_leak.rs"]
mod media_change_leak;
#[path = "media_change_walk.rs"]
mod media_change_walk;
#[path = "messaging.rs"]
mod messaging;
#[path = "module_fetch_share.rs"]
mod module_fetch_share;
#[path = "module_threads.rs"]
mod module_threads;
#[path = "modules.rs"]
mod modules;
#[path = "node_handles.rs"]
mod node_handles;
#[path = "node_identity.rs"]
mod node_identity;
#[path = "node_list.rs"]
mod node_list;
#[path = "node_order.rs"]
mod node_order;
#[path = "observers.rs"]
mod observers;
#[path = "page_refill.rs"]
mod page_refill;
#[path = "page_refill_hidden.rs"]
mod page_refill_hidden;
#[path = "performance_timing.rs"]
mod performance_timing;
#[path = "prefetch.rs"]
mod prefetch;
#[path = "prelude_apis.rs"]
mod prelude_apis;
#[path = "prepared.rs"]
mod prepared;
#[path = "range.rs"]
mod range;
#[path = "script_budget.rs"]
mod script_budget;
#[path = "script_fetch.rs"]
mod script_fetch;
#[path = "script_slices.rs"]
mod script_slices;
#[path = "sethtml_depth.rs"]
mod sethtml_depth;
#[path = "sethtml_estimate.rs"]
mod sethtml_estimate;
#[path = "storage_disk.rs"]
mod storage_disk;
#[path = "storage_hardening.rs"]
mod storage_hardening;
#[path = "style_attribute_reads.rs"]
mod style_attribute_reads;
#[path = "style_declaration.rs"]
mod style_declaration;
#[path = "tick_costs.rs"]
mod tick_costs;
#[path = "tree_changes.rs"]
mod tree_changes;
#[path = "tree_depth.rs"]
mod tree_depth;
#[path = "tree_walker.rs"]
mod tree_walker;
#[path = "url_and_media.rs"]
mod url_and_media;
#[path = "url_attributes.rs"]
mod url_attributes;
#[path = "url_spec.rs"]
mod url_spec;
#[path = "viewport.rs"]
mod viewport;
#[path = "websocket.rs"]
mod websocket;
#[path = "websocket_threads.rs"]
mod websocket_threads;
#[path = "window_identity.rs"]
mod window_identity;
#[path = "worker_threads.rs"]
mod worker_threads;
#[path = "workers.rs"]
mod workers;
#[path = "wrappers.rs"]
mod wrappers;
#[path = "xhr.rs"]
mod xhr;
