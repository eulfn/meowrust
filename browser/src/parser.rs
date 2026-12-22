/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! From words to an address. Ours, not servoshell's: the rules are the ones both browsers of this repository share.

use std::path::Path;

use meow_nav::{EntryError, parse_entry};
use url::Url;

/// What was typed in the address row: an address, or a search on the engine the settings file names. The `servo:` and
/// `meow:` pages are the browser's own.
pub(crate) fn typed_url(input: &str, cwd: &Path) -> Result<Url, EntryError> {
    match Url::parse(input.trim()) {
        Ok(url) if matches!(url.scheme(), "servo" | "meow") => Ok(url),
        _ => parse_entry(input, cwd),
    }
}

/// The page to start with. On the command line the name of a file means that file, even one that reads as a host
/// (`notes.md`).
pub(crate) fn start_url(input: &str, cwd: &Path) -> Result<Url, EntryError> {
    let path = cwd.join(input);
    if !input.is_empty()
        && Url::parse(input) == Err(url::ParseError::RelativeUrlWithoutBase)
        && path.exists()
        && let Ok(url) = Url::from_file_path(path)
    {
        return Ok(url);
    }
    typed_url(input, cwd)
}
