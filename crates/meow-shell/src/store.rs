//! The profile's files (`meow_profile::store`), and handing them to this engine's network and script crates.

pub use meow_profile::store::*;

/// Point `localStorage` at this profile's storage directory (S1): the data home's `meowrust/storage`,
/// or `None` when there is no absolute data home, which makes storage a no-op instead of a write under
/// the working directory. Called on the window thread at startup, before any document is built — a
/// page's scripts write `localStorage` while it is parsed. The same call tightens a profile written
/// before the 0600/0700 rule existed (see [`tighten_profile`]).
pub fn use_profile_storage() {
    meow_js::set_storage_dir(data_home().map(|home| home.join("meowrust/storage")));
    tighten_profile();
}

/// Keep the profile's persistent cookies across runs (Saved cookies outlive the run): the data home's
/// `meowrust/cookies` folder, or `None` when there is no absolute data home, which keeps the jar in
/// memory for this run only. Called at startup by the session's owner, before any request is made, so the
/// first page's request already carries the saved login.
pub fn use_profile_cookies() {
    meow_net::set_cookie_dir(data_home().map(|home| home.join("meowrust/cookies")));
}

/// Keep downloaded pages and their files across runs (The page cache outlives the run), in
/// `$XDG_CACHE_HOME/meowrust/http` or `~/.cache/meowrust/http`: a folder the user, or a disk cleaner,
/// may delete at any time. Called beside [`use_profile_cookies`], by the session's owner alone.
pub fn use_profile_cache() {
    let home = dir_from(
        std::env::var_os("XDG_CACHE_HOME"),
        std::env::var_os("HOME"),
        ".cache",
    );
    meow_net::set_cache_dir(home.map(|home| home.join("meowrust/http")));
}

/// Hand `document.cookie` the network crate's cookie jar (Script cookies use the real jar): the jar a
/// page's own requests use, so a script reads what its requests carry, less the `HttpOnly` cookies,
/// and a write is filed as that page's server would file it. Called on the window thread at startup,
/// before any document is built, beside [`use_profile_storage`].
pub fn use_cookie_jar() {
    meow_js::set_cookie_provider(Some(meow_js::CookieProvider {
        read: meow_net::document_cookie,
        write: meow_net::set_document_cookie,
    }));
}
