/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! meowrust: what a page's `SourceBuffer` asks of the player. All times are in seconds.

use std::ops::Range;

/// The bytes do not follow their format.
#[derive(Debug, PartialEq)]
pub struct BadData;

/// What the first bytes of a stream say about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourceInit {
    pub duration: Option<f64>,
    pub audio_tracks: usize,
    pub video_tracks: usize,
    pub width: u32,
    pub height: u32,
}

pub trait SourceBuffer: Send + Sync {
    /// The frames in the bytes are in the buffer when this returns. Answers with what a stream's first bytes say, if
    /// there were any.
    fn append(&self, data: &[u8]) -> Result<Option<SourceInit>, BadData>;
    /// <https://w3c.github.io/media-source/#sourcebuffer-reset-parser-state>
    fn reset_parser(&self);
    fn is_inside_segment(&self) -> bool;
    fn change_type(&self, mime: &str);
    fn remove(&self, from: f64, to: f64);
    fn buffered(&self) -> Vec<Range<f64>>;
    /// The end of the last frame, and the start of the last one.
    fn highest(&self) -> Option<(f64, f64)>;
    /// Makes room for more by taking away what was played. `false`: the buffer is full.
    fn make_room(&self, position: f64, more: usize) -> bool;
    fn offset(&self) -> f64;
    fn set_offset(&self, offset: f64);
    fn set_window(&self, from: f64, to: f64);
    fn set_sequence(&self, sequence: bool);
    /// The page took the buffer away: its tracks end.
    fn detach(&self);
}
