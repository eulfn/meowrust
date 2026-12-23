/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! meowrust: the player's side of Media Source Extensions.
//!
//! What a page appends to a `SourceBuffer` is cut into frames, which are kept by time. The player gets them through one
//! `appsrc` a track, from the key frame before the time it asks for. So a seek, `remove()`, `buffered` and another quality
//! in the middle are all work on lists of frames. Bytes handed on as they are cannot do that: `matroskademux` refuses to
//! seek in them. GStreamer's own library for this (`gstreamer-mse-1.0`, 1.26.2) locks up as soon as there are two buffers.
//!
//! One lock for everything. It is never held while a frame is handed to the player, which asks for the next one at once.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use glib::subclass::prelude::*;
use gstreamer::prelude::*;
use gstreamer::subclass::prelude::*;
use servo_media_player::source_buffer::{BadData, SourceBuffer, SourceInit};

/// Nanoseconds. Signed: a page can move media to before 0.
type Time = i64;
const MS: Time = 1_000_000;
/// 73 years. A page or a file can name any time, and live streams count theirs from 1970. The sum of three up to here still is one.
const FAR: Time = Time::MAX / 4;
/// What one frame may last, 4 years: ten times that is counted with.
const LONG: Time = Time::MAX / 64;
/// Two frames this close belong together: containers round their times.
const NEAR: Time = 100 * MS;
/// Many files begin a little after 0, and the player begins by asking for 0.
const NEAR_START: Time = 500 * MS;
/// What a buffer may hold before the page is told that it is full: about what Chrome allows.
const LIMIT_VIDEO: usize = 150 * 1024 * 1024;
const LIMIT_AUDIO: usize = 12 * 1024 * 1024;

fn seconds(t: Time) -> f64 {
    t as f64 / 1e9
}

fn time(seconds: f64) -> Time {
    // A float too large for the type becomes its largest value, which is what "no end" needs.
    (seconds * 1e9).round() as Time
}

struct Frame {
    buffer: gstreamer::Buffer,
    caps: gstreamer::Caps,
    from: Time,
    to: Time,
    key: bool,
    /// Counts the runs of frames that were appended one after the other.
    group: u32,
}

impl Frame {
    /// With what is kept for each: a file can have millions of frames with nothing in them.
    fn bytes(&self) -> usize {
        self.buffer.size() + 512
    }
}

/// The last frame that was handed out.
#[derive(Clone, Copy)]
struct Sent {
    /// By decoding time: the frame's own, and where the next one is expected.
    at: Time,
    next: Time,
    /// The end of what was handed out, by time of showing.
    end: Time,
    group: u32,
}

struct Track {
    owner: usize,
    video: bool,
    caps: gstreamer::Caps,
    /// By decoding time, the order the decoder needs.
    frames: BTreeMap<Time, Frame>,
    /// What `ranges` found, until the frames change: it is asked for many times a second, and an hour has 200,000 frames.
    shown: OnceCell<Vec<Range<Time>>>,
    /// Frames that were replaced while the player was in the middle of them: played on until the next key frame.
    replaced: BTreeMap<Time, Frame>,
    bytes: usize,

    /// Decoding time, end and group of the last frame that was appended, unset at the start of a new group.
    last: Option<(Time, Time)>,
    group: u32,
    group_end: Option<Time>,
    needs_key: bool,

    sent: Option<Sent>,
    /// The time the player asked for, until a frame for it goes out.
    wanted: Option<Time>,
    hungry: bool,
    told_end: bool,
    out: Option<gstreamer_app::AppSrc>,
}

impl Track {
    fn new(owner: usize, video: bool, caps: gstreamer::Caps) -> Self {
        Track {
            owner,
            video,
            caps,
            frames: BTreeMap::new(),
            shown: OnceCell::new(),
            replaced: BTreeMap::new(),
            bytes: 0,
            last: None,
            group: 0,
            group_end: None,
            needs_key: true,
            sent: None,
            wanted: None,
            hungry: false,
            told_end: false,
            out: None,
        }
    }

    fn new_group(&mut self) {
        self.last = None;
        self.group_end = None;
        self.group += 1;
        self.needs_key = true;
    }

    /// Takes a frame away, and those that cannot be decoded without it. The frames of the group that is being appended
    /// stay: they can lie between old ones.
    fn take(&mut self, at: Time, keep: Option<u32>) {
        self.shown.take();
        let mut gone = vec![at];
        gone.extend(
            self.frames
                .range(at + 1..)
                .take_while(|(_, frame)| !frame.key || Some(frame.group) == keep)
                .filter(|(_, frame)| Some(frame.group) != keep)
                .map(|(at, _)| *at),
        );
        for at in gone {
            let Some(frame) = self.frames.remove(&at) else {
                continue;
            };
            self.bytes -= frame.bytes();
            if keep.is_some()
                && self
                    .sent
                    .is_some_and(|sent| at > sent.at && sent.group == frame.group)
            {
                self.replaced.insert(at, frame);
            }
        }
    }

    /// Takes away what is shown between the two times. <https://w3c.github.io/media-source/#sourcebuffer-coded-frame-removal>
    fn remove(&mut self, from: Time, to: Time, keep: Option<u32>) {
        // Decoding time and time of showing are never further apart than this.
        let around = from.saturating_sub(5_000 * MS)..to.saturating_add(5_000 * MS);
        let gone: Vec<Time> = self
            .frames
            .range(around)
            .filter(|(_, frame)| frame.from >= from && frame.from < to && Some(frame.group) != keep)
            .map(|(at, _)| *at)
            .collect();
        for at in gone {
            self.take(at, keep);
        }
    }

    /// <https://w3c.github.io/media-source/#sourcebuffer-coded-frame-processing>, from step 1.6 on.
    fn add(&mut self, mut frame: Frame, at: Time) {
        self.shown.take();
        if self.needs_key && !frame.key {
            return;
        }
        self.needs_key = false;
        if frame.to <= frame.from {
            // WebM seldom says how long a frame lasts: as long as the one before, until the next one tells.
            let before = self.last.map_or(33 * MS, |(_, length)| length);
            frame.to = frame.from + before;
        }
        frame.group = self.group;
        // Only at the front of the group: a frame that is shown before others of its own group replaces nothing.
        if self.group_end.is_none_or(|end| end <= frame.from + MS) {
            self.remove(frame.from, frame.to - MS / 2, Some(self.group));
        }
        self.group_end = Some(self.group_end.map_or(frame.to, |end| end.max(frame.to)));
        self.bytes += frame.bytes();
        if let Some(old) = self.frames.insert(at, frame) {
            self.bytes -= old.bytes();
        }
    }

    /// What is there, without the holes that are only rounding.
    fn ranges(&self) -> &[Range<Time>] {
        self.shown.get_or_init(|| self.find_ranges())
    }

    fn find_ranges(&self) -> Vec<Range<Time>> {
        let mut shown: Vec<(Time, Time)> = self
            .frames
            .values()
            .map(|frame| (frame.from, frame.to))
            .collect();
        shown.sort_unstable();
        let mut ranges: Vec<Range<Time>> = vec![];
        for (from, to) in shown {
            match ranges.last_mut() {
                Some(last) if from <= last.end + NEAR => last.end = last.end.max(to),
                _ => ranges.push(from..to),
            }
        }
        ranges
    }

    fn next(&mut self) -> Option<(gstreamer::Buffer, gstreamer::Caps)> {
        let at = if let Some(wanted) = self.wanted {
            let near = wanted.saturating_add(if wanted == 0 { NEAR_START } else { NEAR });
            // Nothing for that time yet: it is waited for.
            self.frames
                .values()
                .find(|frame| frame.from <= near && frame.to > wanted)?;
            let from = self
                .frames
                .iter()
                .rev()
                .find(|(_, frame)| frame.key && frame.from <= near);
            *from?.0
        } else if let Some(sent) = self.sent {
            let next = self
                .frames
                .range(sent.at + 1..)
                .find(|(_, frame)| frame.key || frame.group == sent.group);
            let next = next.map(|(at, _)| *at);
            let old = self.replaced.range(sent.at + 1..).next().map(|(at, _)| *at);
            if let Some(old) = old.filter(|old| next.is_none_or(|next| *old < next)) {
                let frame = self.replaced.remove(&old)?;
                return Some(self.hand_out(old, &frame));
            }
            // A hole: the player has to wait there, not run on to the other side. Not by the time of showing, in which a
            // frame can be far ahead of those that are decoded after it.
            next.filter(|next| *next <= sent.next + NEAR)?
        } else {
            *self.frames.first_key_value()?.0
        };
        if self.wanted.take().is_some()
            || self
                .sent
                .is_none_or(|sent| sent.group != self.frames[&at].group)
        {
            self.replaced.clear();
        }
        let frame = self.frames.remove(&at)?;
        let out = self.hand_out(at, &frame);
        self.frames.insert(at, frame);
        Some(out)
    }

    fn hand_out(&mut self, at: Time, frame: &Frame) -> (gstreamer::Buffer, gstreamer::Caps) {
        self.sent = Some(Sent {
            at,
            next: at + frame.to - frame.from,
            end: self.sent.map_or(frame.to, |sent| sent.end.max(frame.to)),
            group: frame.group,
        });
        (frame.buffer.clone(), frame.caps.clone())
    }
}

struct Buffer {
    /// Has had its first bytes, so its tracks are known.
    ready: bool,
    gone: bool,
    offset: Time,
    window: Range<Time>,
    sequence: bool,
    /// In "sequence" mode: where the next frame goes.
    group_start: Option<Time>,
    /// The end of what was appended since the last start of a group, over all tracks.
    group_end: Time,
}

#[derive(Default)]
struct State {
    tracks: Vec<Track>,
    buffers: Vec<Buffer>,
    duration: Option<Time>,
    /// The page said that nothing more comes.
    ended: bool,
    /// Where the page last sent the player.
    target: Time,
    /// Since when that has not reached us.
    asked: Option<Instant>,
    source: Option<glib::WeakRef<ServoMediaSourceSrc>>,
    pipeline: Option<glib::WeakRef<gstreamer::Element>>,
    shown: bool,
    closed: bool,
}

impl State {
    fn of(&mut self, owner: usize) -> impl Iterator<Item = &mut Track> {
        self.tracks
            .iter_mut()
            .filter(move |track| track.owner == owner)
    }

    /// Until when the player can go on from there: the end of the shortest track. `None`: as far as there is anything.
    fn runs_until(&self, position: Time) -> Option<Time> {
        let mut until: Option<Time> = None;
        let playing = self
            .tracks
            .iter()
            .filter(|track| !self.buffers[track.owner].gone);
        for track in playing {
            // The player already has what was handed out, also when it is being replaced here.
            let old = track.replaced.values().map(|frame| frame.to).max();
            let position = position.max(track.sent.map_or(position, |sent| {
                old.map_or(sent.end, |old| old.max(sent.end))
            }));
            let ranges = track.ranges();
            let here = ranges
                .iter()
                .find(|r| r.start <= position.saturating_add(NEAR) && r.end > position - NEAR);
            let is_last = here.is_some() && here == ranges.last();
            if self.ended && (is_last || ranges.last().is_none_or(|last| last.end <= position)) {
                continue;
            }
            let end = here.map_or(position, |r| r.end);
            until = Some(until.map_or(end, |until| until.min(end)));
        }
        until
    }
}

/// All `SourceBuffer`s of one player.
#[derive(Clone, Default)]
pub struct MediaSource(Arc<(Mutex<State>, Condvar)>);

impl MediaSource {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.0.lock().unwrap()
    }

    pub fn add_buffer(&self, mime: &str) -> Option<GStreamerSourceBuffer> {
        let mut state = self.lock();
        // The player takes its tracks once.
        if state.shown {
            return None;
        }
        state.buffers.push(Buffer {
            ready: false,
            gone: false,
            offset: 0,
            window: 0..Time::MAX,
            sequence: false,
            group_start: None,
            group_end: 0,
        });
        Some(GStreamerSourceBuffer {
            id: state.buffers.len() - 1,
            source: self.clone(),
            cutter: Mutex::new(Cutter::new(is_mp4(mime))),
        })
    }

    pub fn set_duration(&self, duration: f64) {
        let outs = {
            let mut state = self.lock();
            state.duration = (duration.is_finite() && duration >= 0.).then(|| time(duration));
            state.duration.map(|d| (d, outs(&state)))
        };
        for (duration, out) in outs
            .into_iter()
            .flat_map(|(d, outs)| outs.into_iter().map(move |out| (d, out)))
        {
            out.set_duration(gstreamer::ClockTime::from_nseconds(duration as u64));
        }
    }

    /// Nothing more comes (`true`), or something does after all. Answers whether the player has to seek to where it is: it
    /// was told that this is the end, and takes data again only after a seek.
    pub fn set_ended(&self, ended: bool) -> bool {
        self.lock().ended = ended;
        self.feed();
        !ended && self.lock().tracks.iter().any(|track| track.told_end)
    }

    /// To call before the player seeks. It finishes one seek before it begins the next, and it finishes it only with data. So
    /// a seek that still waits for data gets what the page wants now, or it could wait for ever.
    pub fn seek(&self, to: f64) {
        let mut state = self.lock();
        let to = time(to);
        state.target = to;
        state.asked = state.shown.then(Instant::now);
        for track in state
            .tracks
            .iter_mut()
            .filter(|track| track.wanted.is_some())
        {
            track.wanted = Some(to);
        }
        drop(state);
        self.feed();
    }

    /// Gives the player what it has asked for.
    fn feed(&self) {
        let tracks = self.lock().tracks.len();
        for n in 0..tracks {
            loop {
                let mut state = self.lock();
                let ended = state.ended || state.buffers[state.tracks[n].owner].gone;
                let track = &mut state.tracks[n];
                let Some(out) = track
                    .out
                    .clone()
                    .filter(|_| track.hungry && !track.told_end)
                else {
                    break;
                };
                if let Some((buffer, caps)) = track.next() {
                    drop(state);
                    let sample = gstreamer::Sample::builder()
                        .buffer(&buffer)
                        .caps(&caps)
                        .build();
                    if out.push_sample(&sample).is_err() {
                        break;
                    }
                } else {
                    // A seek into a hole at the end is not the end.
                    let at_end = track
                        .wanted
                        .is_none_or(|t| track.frames.values().all(|frame| frame.to <= t));
                    track.told_end = ended && at_end;
                    let tell = track.told_end;
                    drop(state);
                    if tell {
                        let _ = out.end_of_stream();
                    }
                    break;
                }
            }
        }
        self.0.1.notify_all();
    }

    /// Shows the player its tracks, once every buffer has had its first bytes.
    fn show(&self) {
        let (source, tracks) = {
            let mut state = self.lock();
            let ready = !state.tracks.is_empty() && state.buffers.iter().all(|b| b.ready || b.gone);
            let Some(source) = state
                .source
                .as_ref()
                .and_then(|s| s.upgrade())
                .filter(|_| ready && !state.shown)
            else {
                return;
            };
            state.shown = true;
            let mut tracks = vec![];
            for n in 0..state.tracks.len() {
                let duration = state.duration;
                let track = &mut state.tracks[n];
                let out = self.input(n, duration);
                out.set_caps(Some(&track.caps));
                track.out = Some(out.clone());
                let kind = if track.video {
                    gstreamer::StreamType::VIDEO
                } else {
                    gstreamer::StreamType::AUDIO
                };
                let name = format!("media-source-{n}");
                let stream = gstreamer::Stream::new(
                    Some(&name),
                    Some(&track.caps),
                    kind,
                    gstreamer::StreamFlags::empty(),
                );
                tracks.push((out, stream));
            }
            (source, tracks)
        };
        source.show(tracks);
    }

    fn input(&self, n: usize, duration: Option<Time>) -> gstreamer_app::AppSrc {
        let (need, enough, seek) = (
            Arc::downgrade(&self.0),
            Arc::downgrade(&self.0),
            Arc::downgrade(&self.0),
        );
        let with = |weak: &Weak<(Mutex<State>, Condvar)>| weak.upgrade().map(MediaSource);
        let input = gstreamer_app::AppSrc::builder()
            .format(gstreamer::Format::Time)
            .stream_type(gstreamer_app::AppStreamType::Seekable)
            .duration(duration.map_or(u64::MAX, |d| d as u64))
            .max_bytes(0)
            .callbacks(
                gstreamer_app::AppSrcCallbacks::builder()
                    .need_data(move |_, _| {
                        if let Some(source) = with(&need) {
                            source.lock().tracks[n].hungry = true;
                            source.feed();
                        }
                    })
                    .enough_data(move |_| {
                        if let Some(source) = with(&enough) {
                            source.lock().tracks[n].hungry = false;
                        }
                    })
                    .seek_data(move |_, to| {
                        if let Some(source) = with(&seek) {
                            let mut state = source.lock();
                            // The player begins with 0, also when the page has sent it elsewhere already.
                            let to = if to == 0 { state.target } else { to as Time };
                            state.asked = None;
                            let track = &mut state.tracks[n];
                            track.wanted = Some(to);
                            track.sent = None;
                            track.replaced.clear();
                            (track.hungry, track.told_end) = (false, false);
                        }
                        true
                    })
                    .build(),
            )
            .build();
        // Little: what has gone out cannot be replaced any more. By time: a byte is much longer in a low quality.
        input.set_property("max-time", 1_000 * MS as u64);
        input
    }

    /// The player has made its source and starts. `tell` hears when it runs dry, and when it goes on.
    pub fn attach(
        &self,
        source: &ServoMediaSourceSrc,
        pipeline: &gstreamer::Element,
        tell: impl Fn(bool) + Send + 'static,
    ) {
        *source.imp().media.lock().unwrap() = Some(self.clone());
        self.lock().pipeline = Some(pipeline.downgrade());
        // With a thread for each picture FFmpeg holds back as many as there are processors: the picture stops before the
        // sound does, and a seek to near the end of the data never shows any.
        // shortcut: one thread, 200 pictures a second at 1080p (H.264). For more: `max-threads`, and a few held back.
        if let Some(bin) = pipeline.dynamic_cast_ref::<gstreamer::Bin>() {
            bin.connect_deep_element_added(|_, _, element| {
                if element.has_property("thread-type") {
                    element.set_property_from_str("thread-type", "slice");
                }
            });
        }
        let weak = Arc::downgrade(&self.0);
        let _ = std::thread::Builder::new()
            .name("MediaSource".into())
            .spawn(move || watch(&weak, tell));
    }

    /// The player is gone.
    pub fn close(&self) {
        self.lock().closed = true;
        self.0.1.notify_all();
    }
}

fn outs(state: &State) -> Vec<gstreamer_app::AppSrc> {
    state
        .tracks
        .iter()
        .filter_map(|track| track.out.clone())
        .collect()
}

/// Holds the player when it comes to the end of what is there, and lets it go on when there is more. Without that its clock
/// runs on, and what comes later is too late to be shown. `GstPlay` does the holding when it is told of "buffering".
fn watch(weak: &Weak<(Mutex<State>, Condvar)>, tell: impl Fn(bool)) {
    let mut held = false;
    loop {
        let Some(shared) = weak.upgrade() else {
            return;
        };
        let source = MediaSource(shared);
        let (pipeline, element) = {
            let state = source.lock();
            if state.closed {
                return;
            }
            let Some(pipeline) = state.pipeline.as_ref().and_then(|p| p.upgrade()) else {
                return;
            };
            (pipeline, state.source.as_ref().and_then(|s| s.upgrade()))
        };
        let mut wait = Duration::from_millis(500);
        let (_, current, pending) = pipeline.state(gstreamer::ClockTime::ZERO);
        let playing =
            current == gstreamer::State::Playing && pending == gstreamer::State::VoidPending;
        // The player pauses before it seeks, and it is only paused once it has a next picture. There may be none: a decoder
        // can hold the last ones back. Then it gets one from where it is to go.
        let (asked, waits, target) = {
            let state = source.lock();
            let waits = state.tracks.iter().any(|track| track.wanted.is_some());
            (state.asked, waits, state.target)
        };
        if let Some(asked) = asked.filter(|_| !waits && pending == gstreamer::State::Paused) {
            // `GstPlay` itself puts a seek off for up to 250 ms.
            let left = Duration::from_millis(300).saturating_sub(asked.elapsed());
            if left.is_zero() {
                source.lock().asked = None;
                let to = gstreamer::ClockTime::from_nseconds(target as u64);
                let _ = pipeline.seek_simple(gstreamer::SeekFlags::FLUSH, to);
            }
            wait = left.max(Duration::from_millis(10));
        } else if asked.is_some() {
            wait = Duration::from_millis(100);
        }
        if let Some(element) = element.filter(|_| playing || held)
            && let Some(position) = pipeline.query_position::<gstreamer::ClockTime>()
        {
            let position = position.nseconds() as Time;
            let left = source
                .lock()
                .runs_until(position)
                .map(|until| until - position);
            let now = match left {
                Some(left) if held => left < NEAR_START,
                Some(left) => left < 50 * MS,
                None => false,
            };
            if now != held {
                held = now;
                let message = gstreamer::message::Buffering::builder(if held { 0 } else { 100 })
                    .src(&element)
                    .build();
                let _ = element.post_message(message);
                tell(held);
            }
            if let Some(left) = left.filter(|_| !held) {
                let until = (left - 40 * MS).clamp(10 * MS, 500 * MS) as u64;
                wait = wait.min(Duration::from_nanos(until));
            }
        }
        drop(pipeline);
        // Waits with the lock given back; every append, seek and end wakes it.
        let state = source.lock();
        if state.closed {
            return;
        }
        drop(source.0.1.wait_timeout(state, wait));
    }
}

/// One `SourceBuffer`.
pub struct GStreamerSourceBuffer {
    id: usize,
    source: MediaSource,
    cutter: Mutex<Cutter>,
}

impl GStreamerSourceBuffer {
    /// Starts a demuxer with the stream's first bytes.
    fn start(&self, cutter: &mut Cutter) -> Result<SourceInit, BadData> {
        if cutter.init.is_empty() {
            return Err(BadData);
        }
        for track in self.source.lock().of(self.id) {
            track.new_group();
        }
        let demuxer = Demuxer::new(cutter.scan.mp4, self.id, &self.source).ok_or(BadData)?;
        demuxer.push(cutter.init.clone())?;
        let init = demuxer.init();
        let had = {
            let mut state = self.source.lock();
            state.of(self.id).count()
        };
        // Other tracks than the first time are an error, says the standard.
        if init.audio_tracks + init.video_tracks == 0
            || init.audio_tracks + init.video_tracks != had
        {
            return Err(BadData);
        }
        cutter.demuxer = Some(demuxer);
        Ok(init)
    }
}

impl SourceBuffer for GStreamerSourceBuffer {
    // shortcut: runs on the caller's thread, some milliseconds for a megabyte; a thread of its own if pages stutter.
    fn append(&self, data: &[u8]) -> Result<Option<SourceInit>, BadData> {
        let mut cutter = self.cutter.lock().unwrap();
        let mut init = None;
        for piece in cutter.scan.split(data)? {
            match piece {
                Piece::Init(bytes) => {
                    cutter.init = bytes;
                    cutter.demuxer = None;
                    init = Some(self.start(&mut cutter)?);
                },
                Piece::Media(bytes) => {
                    if cutter.demuxer.is_none() {
                        self.start(&mut cutter)?;
                    }
                    cutter.demuxer.as_ref().ok_or(BadData)?.push(bytes)?;
                },
            }
        }
        drop(cutter);
        if init.is_some() {
            self.source.lock().buffers[self.id].ready = true;
        }
        self.source.show();
        self.source.feed();
        Ok(init)
    }

    /// Forgets a segment of which only a part has come.
    fn reset_parser(&self) {
        let mut cutter = self.cutter.lock().unwrap();
        cutter.demuxer = None;
        cutter.scan.reset();
        let mut state = self.source.lock();
        for track in state.of(self.id) {
            track.new_group();
        }
        let buffer = &mut state.buffers[self.id];
        if buffer.sequence {
            buffer.group_start = Some(buffer.group_end);
        }
    }

    fn is_inside_segment(&self) -> bool {
        self.cutter.lock().unwrap().scan.is_inside()
    }

    fn change_type(&self, mime: &str) {
        self.reset_parser();
        *self.cutter.lock().unwrap() = Cutter::new(is_mp4(mime));
    }

    fn remove(&self, from: f64, to: f64) {
        for track in self.source.lock().of(self.id) {
            track.remove(time(from), time(to), None);
        }
        self.source.0.1.notify_all();
    }

    /// Where every track of this buffer has something.
    fn buffered(&self) -> Vec<Range<f64>> {
        let mut state = self.source.lock();
        let ended = state.ended;
        let all: Vec<Vec<Range<Time>>> = state
            .of(self.id)
            .map(|track| track.ranges().to_vec())
            .collect();
        let end = all
            .iter()
            .filter_map(|ranges| ranges.last().map(|r| r.end))
            .max()
            .unwrap_or(0);
        let mut all = all.into_iter().map(|mut ranges| {
            if let Some(last) = ranges.last_mut().filter(|_| ended) {
                last.end = end;
            }
            ranges
        });
        let first = all.next().unwrap_or_default();
        all.fold(first, |a, b| both(&a, &b))
            .into_iter()
            .map(|r| seconds(r.start.max(0))..seconds(r.end))
            .collect()
    }

    fn highest(&self) -> Option<(f64, f64)> {
        let mut state = self.source.lock();
        let frames = state.of(self.id).filter_map(|track| {
            let last = track.frames.values().rev().take(32);
            last.map(|frame| (frame.to, frame.from))
                .reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)))
        });
        frames
            .reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)))
            .map(|(to, from)| (seconds(to), seconds(from)))
    }

    fn make_room(&self, position: f64, more: usize) -> bool {
        let mut state = self.source.lock();
        let video = state.of(self.id).any(|track| track.video);
        let limit = if video { LIMIT_VIDEO } else { LIMIT_AUDIO };
        let held = |state: &mut State| state.of(self.id).map(|track| track.bytes).sum::<usize>();
        if held(&mut state) + more <= limit {
            return true;
        }
        let keep_from = time(position) - 10_000 * MS;
        for track in state.of(self.id) {
            // Up to a key frame, else what is still needed goes too.
            let to = track
                .frames
                .values()
                .filter(|frame| frame.key && frame.from <= keep_from)
                .map(|frame| frame.from)
                .max();
            if let Some(to) = to {
                track.remove(Time::MIN, to, None);
            }
        }
        // An append larger than everything is let into an empty buffer.
        let left = held(&mut state);
        left == 0 || left + more <= limit
    }

    fn offset(&self) -> f64 {
        seconds(self.source.lock().buffers[self.id].offset)
    }

    fn set_offset(&self, offset: f64) {
        let mut state = self.source.lock();
        for track in state.of(self.id) {
            track.new_group();
        }
        let buffer = &mut state.buffers[self.id];
        buffer.offset = time(offset).clamp(-FAR, FAR);
        if buffer.sequence {
            buffer.group_start = Some(buffer.offset);
        }
    }

    fn set_window(&self, from: f64, to: f64) {
        self.source.lock().buffers[self.id].window = time(from)..time(to);
    }

    fn set_sequence(&self, sequence: bool) {
        let mut state = self.source.lock();
        let buffer = &mut state.buffers[self.id];
        buffer.sequence = sequence;
        buffer.group_start = sequence.then_some(buffer.group_end);
    }

    fn detach(&self) {
        self.cutter.lock().unwrap().demuxer = None;
        {
            let mut state = self.source.lock();
            state.buffers[self.id].gone = true;
            for track in state.of(self.id) {
                track.frames.clear();
                track.shown.take();
                track.replaced.clear();
                track.bytes = 0;
            }
        }
        self.source.show();
        self.source.feed();
    }
}

fn is_mp4(mime: &str) -> bool {
    mime.split(';')
        .next()
        .is_some_and(|kind| kind.trim().to_ascii_lowercase().ends_with("/mp4"))
}

/// Where both have something.
fn both(a: &[Range<Time>], b: &[Range<Time>]) -> Vec<Range<Time>> {
    let mut out = vec![];
    for a in a {
        for b in b {
            let (start, end) = (a.start.max(b.start), a.end.min(b.end));
            if start < end {
                out.push(start..end);
            }
        }
    }
    out
}

struct Cutter {
    scan: Scan,
    /// The stream's first bytes. After `abort()` the page goes on without sending them again.
    init: Vec<u8>,
    demuxer: Option<Demuxer>,
}

impl Cutter {
    fn new(mp4: bool) -> Self {
        Cutter {
            scan: Scan {
                mp4,
                head: vec![],
                left: 0,
                init: None,
                closing: false,
                started: false,
            },
            init: vec![],
            demuxer: None,
        }
    }
}

enum Piece {
    Init(Vec<u8>),
    Media(Vec<u8>),
}

/// Finds the first bytes of a stream (before the first `moof`, before the first `Cluster`) in what is appended, however it
/// is split. Everything else goes on to the demuxer unread.
struct Scan {
    mp4: bool,
    /// The start of a box or element whose size is not known yet.
    head: Vec<u8>,
    /// Bytes of the current box or element that are still to come.
    left: u64,
    /// The first bytes, while they come.
    init: Option<Vec<u8>>,
    /// The last of the first bytes are coming: `moov`, `Tracks`.
    closing: bool,
    /// Has seen first bytes.
    started: bool,
}

const EBML: u64 = 0x1a45_dfa3;
const SEGMENT: u64 = 0x1853_8067;
const TRACKS: u64 = 0x1654_ae6b;
const CLUSTER: u64 = 0x1f43_b675;

impl Scan {
    fn reset(&mut self) {
        self.head.clear();
        self.left = 0;
        self.init = None;
        self.closing = false;
    }

    fn is_inside(&self) -> bool {
        !self.head.is_empty() || self.left > 0 || self.init.is_some()
    }

    fn split(&mut self, mut data: &[u8]) -> Result<Vec<Piece>, BadData> {
        let mut out = vec![];
        while !data.is_empty() {
            if self.left > 0 {
                let (now, rest) = data.split_at(self.left.min(data.len() as u64) as usize);
                self.left -= now.len() as u64;
                data = rest;
                self.collect(now, &mut out);
            } else {
                self.head.push(data[0]);
                data = &data[1..];
                let Some((id, size)) = self.header()? else {
                    continue;
                };
                let head = std::mem::take(&mut self.head);
                self.enter(id)?;
                self.left = size;
                self.collect(&head, &mut out);
            }
            if self.left == 0 && self.closing {
                (self.closing, self.started) = (false, true);
                out.extend(self.init.take().map(Piece::Init));
            }
        }
        Ok(out)
    }

    /// What the box or element is, and how much of it follows. `None`: more of its start is needed.
    fn header(&self) -> Result<Option<(u64, u64)>, BadData> {
        let head = &self.head[..];
        let number = |bytes: &[u8]| bytes.iter().fold(0u64, |n, byte| n << 8 | u64::from(*byte));
        if self.mp4 {
            if head.len() < 8 {
                return Ok(None);
            }
            const KNOWN: [&[u8]; 14] = [
                b"ftyp", b"styp", b"moov", b"moof", b"mdat", b"sidx", b"ssix", b"prft", b"emsg",
                b"free", b"skip", b"pdin", b"mfra", b"uuid",
            ];
            if !KNOWN.contains(&&head[4..8]) {
                return Err(BadData);
            }
            let left = match number(&head[..4]) {
                0 => u64::MAX,
                1 if head.len() < 16 => return Ok(None),
                1 => number(&head[8..16]).checked_sub(16).ok_or(BadData)?,
                size => size.checked_sub(8).ok_or(BadData)?,
            };
            return Ok(Some((number(&head[4..8]), left)));
        }
        let length = |byte: u8| byte.leading_zeros() as usize + 1;
        let id = length(head[0]);
        if id > 4 {
            return Err(BadData);
        }
        let Some(first) = head.get(id) else {
            return Ok(None);
        };
        let size = length(*first);
        if size > 8 {
            return Err(BadData);
        }
        if head.len() < id + size {
            return Ok(None);
        }
        let all = (1u64 << (7 * size)) - 1;
        let left = number(&head[id..]) & all;
        let id = number(&head[..id]);
        // What holds everything, or does not say how long it is: its parts are looked at one by one.
        Ok(Some((
            id,
            if id == SEGMENT || left == all {
                0
            } else {
                left
            },
        )))
    }

    fn enter(&mut self, id: u64) -> Result<(), BadData> {
        const FTYP: u64 = u32::from_be_bytes(*b"ftyp") as u64;
        const MOOV: u64 = u32::from_be_bytes(*b"moov") as u64;
        const MOOF: u64 = u32::from_be_bytes(*b"moof") as u64;
        const MDAT: u64 = u32::from_be_bytes(*b"mdat") as u64;
        let (starts, closes) = if self.mp4 {
            ([FTYP, MOOV], MOOV)
        } else {
            ([EBML, EBML], TRACKS)
        };
        if starts.contains(&id) && self.init.is_none() {
            self.init = Some(vec![]);
        }
        self.closing = id == closes && self.init.is_some();
        let media = if self.mp4 {
            id == MOOF || id == MDAT
        } else {
            self.init.is_none() || id == CLUSTER
        };
        if media && (!self.started || self.init.is_some()) {
            return Err(BadData);
        }
        Ok(())
    }

    fn collect(&mut self, bytes: &[u8], out: &mut Vec<Piece>) {
        if let Some(init) = &mut self.init {
            return init.extend_from_slice(bytes);
        }
        // Only what comes before any first bytes is dropped here: boxes that say nothing.
        match out.last_mut() {
            Some(Piece::Media(piece)) => piece.extend_from_slice(bytes),
            _ if self.started => out.push(Piece::Media(bytes.to_vec())),
            _ => {},
        }
    }
}

/// Makes frames of bytes: `qtdemux` or `matroskademux`, called by hand. Everything happens inside `push`.
struct Demuxer {
    element: gstreamer::Element,
    pad: gstreamer::Pad,
    found: Arc<Mutex<SourceInit>>,
    /// The pads that take the frames: a link alone does not keep its other end.
    _takers: Arc<Mutex<Vec<gstreamer::Pad>>>,
}

impl Demuxer {
    fn new(mp4: bool, id: usize, source: &MediaSource) -> Option<Self> {
        let name = if mp4 { "qtdemux" } else { "matroskademux" };
        let element = gstreamer::ElementFactory::make(name).build().ok()?;
        let found = Arc::new(Mutex::new(SourceInit::default()));
        let takers = Arc::new(Mutex::new(vec![]));
        let (seen, keep, weak) = (found.clone(), takers.clone(), Arc::downgrade(&source.0));
        element.connect_pad_added(move |_, pad| {
            let Some(source) = weak.upgrade().map(MediaSource) else {
                return;
            };
            let caps = pad.current_caps().unwrap_or_else(|| pad.query_caps(None));
            let Some(about) = caps.structure(0) else {
                return;
            };
            let video = about.name().starts_with("video/");
            if !video && !about.name().starts_with("audio/") {
                return;
            }
            let nth = {
                let mut seen = seen.lock().unwrap();
                if let Some(duration) = pad
                    .query_duration::<gstreamer::ClockTime>()
                    .filter(|d| !d.is_zero())
                {
                    seen.duration = Some(duration.seconds_f64());
                }
                if video {
                    let side = |name| about.get::<i32>(name).unwrap_or(0) as u32;
                    (seen.width, seen.height) = (side("width"), side("height"));
                    seen.video_tracks += 1;
                    seen.video_tracks - 1
                } else {
                    seen.audio_tracks += 1;
                    seen.audio_tracks - 1
                }
            };
            let Some(track) = source.track(id, video, nth, &caps) else {
                return;
            };
            let weak = Arc::downgrade(&source.0);
            let into = gstreamer::Pad::builder(gstreamer::PadDirection::Sink)
                .chain_function(move |pad, _, buffer| {
                    if let Some(source) = weak.upgrade().map(MediaSource) {
                        source.take(track, mp4, pad, buffer);
                    }
                    Ok(gstreamer::FlowSuccess::Ok)
                })
                .event_function(|_, _, _| true)
                .build();
            let _ = into.set_active(true);
            let _ = pad.link(&into);
            keep.lock().unwrap().push(into);
        });
        let pad = gstreamer::Pad::builder(gstreamer::PadDirection::Src).build();
        element.set_state(gstreamer::State::Playing).ok()?;
        pad.set_active(true).ok()?;
        pad.link(&element.static_pad("sink")?).ok()?;
        pad.push_event(gstreamer::event::StreamStart::new("append"));
        pad.push_event(gstreamer::event::Segment::new(
            &gstreamer::FormattedSegment::<gstreamer::format::Bytes>::new(),
        ));
        Some(Demuxer {
            element,
            pad,
            found,
            _takers: takers,
        })
    }

    fn push(&self, bytes: Vec<u8>) -> Result<(), BadData> {
        self.pad
            .push(gstreamer::Buffer::from_slice(bytes))
            .map(|_| ())
            .map_err(|_| BadData)
    }

    fn init(&self) -> SourceInit {
        self.found.lock().unwrap().clone()
    }
}

impl Drop for Demuxer {
    fn drop(&mut self) {
        let _ = self.element.set_state(gstreamer::State::Null);
    }
}

impl MediaSource {
    /// The track of a buffer for the demuxer's nth picture or sound: a new one the first time.
    fn track(
        &self,
        owner: usize,
        video: bool,
        nth: usize,
        caps: &gstreamer::Caps,
    ) -> Option<usize> {
        let mut state = self.lock();
        let mut same = state
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.owner == owner && t.video == video);
        let known = same.nth(nth).map(|(n, _)| n);
        if known.is_none() && !state.buffers[owner].ready {
            state.tracks.push(Track::new(owner, video, caps.clone()));
            return Some(state.tracks.len() - 1);
        }
        known
    }

    /// One frame from the demuxer. <https://w3c.github.io/media-source/#sourcebuffer-coded-frame-processing>
    fn take(&self, n: usize, mp4: bool, pad: &gstreamer::Pad, mut buffer: gstreamer::Buffer) {
        let (Some(pts), Some(caps)) = (buffer.pts(), pad.current_caps()) else {
            return;
        };
        // An edit list moves the start of the media. Not for WebM: `matroskademux` calls the first time it sees 0.
        let segment = pad
            .sticky_event::<gstreamer::event::Segment>(0)
            .filter(|_| mp4);
        let segment =
            segment.and_then(|e| e.segment().downcast_ref::<gstreamer::ClockTime>().cloned());
        let shift = segment.map_or(0, |s| {
            let of = |t: Option<gstreamer::ClockTime>| t.map_or(0, |t| t.nseconds() as Time);
            of(s.time()).saturating_sub(of(s.start()))
        });
        let mut from = (pts.nseconds() as Time).saturating_add(shift);
        let length = buffer.duration().map_or(0, |d| d.nseconds() as Time);
        let key = !buffer.flags().contains(gstreamer::BufferFlags::DELTA_UNIT);
        let dts = buffer
            .dts()
            .map(|dts| (dts.nseconds() as Time).saturating_add(shift));
        let is_near = |times: &[Time]| times.iter().all(|time| (-FAR..=FAR).contains(time));
        if !is_near(&[from, dts.unwrap_or(0)]) || !(0..=LONG).contains(&length) {
            return;
        }

        let mut state = self.lock();
        let state = &mut *state;
        let track = &mut state.tracks[n];
        let owner = &mut state.buffers[track.owner];
        let mut at = match (dts, track.last) {
            (Some(dts), _) => dts,
            // WebM has only one time: its frames are shown in the order they are decoded.
            (None, _) if !mp4 => from,
            // Decoded before 0, which the demuxer cannot say: it has to stay before those that need it.
            (None, Some((last, length))) => last
                .saturating_sub(owner.offset)
                .saturating_add(length.max(1)),
            (None, None) => from - NEAR,
        };

        if let Some((last, length)) = track.last {
            let step = at.saturating_add(owner.offset).saturating_sub(last);
            if step < 0 || step > (10 * length).max(1_000 * MS) {
                track.new_group();
                if owner.sequence {
                    owner.group_start = Some(owner.group_end);
                }
            }
        }
        if let Some(start) = owner.group_start.take() {
            owner.offset = start.saturating_sub(from);
        }
        from = from.saturating_add(owner.offset);
        at = at.saturating_add(owner.offset);
        let to = from.saturating_add(length);
        if from < owner.window.start
            || to.saturating_sub(MS) > owner.window.end
            || !is_near(&[from, at, to])
        {
            track.needs_key = true;
            return;
        }
        {
            let buffer = buffer.make_mut();
            let clock = |t: Time| {
                u64::try_from(t)
                    .ok()
                    .map(gstreamer::ClockTime::from_nseconds)
            };
            buffer.set_pts(clock(from));
            buffer.set_dts(clock(at));
        }
        // How long the frame before lasted, when the container does not say.
        let mut lasted = length;
        if length == 0
            && let Some((last, _)) = track.last
            && let Some(before) = track.frames.get_mut(&last)
        {
            lasted = before.to - before.from;
            if from > before.from && from - before.from < 1_000 * MS {
                lasted = from - before.from;
                before.to = from;
            }
            track.group_end = Some(from);
        }
        if lasted == 0 {
            lasted = if track.video { 33 * MS } else { 20 * MS };
        }
        owner.group_end = owner.group_end.max(from + lasted);
        track.last = Some((at, lasted));
        track.add(
            Frame {
                buffer,
                caps,
                from,
                to: from + lasted,
                key,
                group: 0,
            },
            at,
        );
    }
}

mod imp {
    use std::sync::LazyLock;

    use super::*;

    #[derive(Default)]
    pub struct ServoMediaSourceSrc {
        pub media: Mutex<Option<MediaSource>>,
        /// The last seek that was passed on.
        pub seek: Arc<Mutex<Option<gstreamer::Seqnum>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ServoMediaSourceSrc {
        const NAME: &'static str = "ServoMediaSourceSrc";
        type Type = super::ServoMediaSourceSrc;
        type ParentType = gstreamer::Bin;
        type Interfaces = (gstreamer::URIHandler,);
    }

    impl ObjectImpl for ServoMediaSourceSrc {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj()
                .set_element_flags(gstreamer::ElementFlags::SOURCE);
        }
    }
    impl GstObjectImpl for ServoMediaSourceSrc {}
    impl BinImpl for ServoMediaSourceSrc {}

    impl ElementImpl for ServoMediaSourceSrc {
        fn metadata() -> Option<&'static gstreamer::subclass::ElementMetadata> {
            static METADATA: LazyLock<gstreamer::subclass::ElementMetadata> = LazyLock::new(|| {
                gstreamer::subclass::ElementMetadata::new(
                    "Media Source Extensions",
                    "Source/Audio/Video",
                    "Feeds the player with the frames of SourceBuffers",
                    "meowrust",
                )
            });
            Some(&*METADATA)
        }

        fn pad_templates() -> &'static [gstreamer::PadTemplate] {
            static TEMPLATES: LazyLock<Vec<gstreamer::PadTemplate>> = LazyLock::new(|| {
                let (src, sometimes) = (
                    gstreamer::PadDirection::Src,
                    gstreamer::PadPresence::Sometimes,
                );
                vec![
                    gstreamer::PadTemplate::new(
                        "src_%u",
                        src,
                        sometimes,
                        &gstreamer::Caps::new_any(),
                    )
                    .unwrap(),
                ]
            });
            TEMPLATES.as_ref()
        }

        fn change_state(
            &self,
            change: gstreamer::StateChange,
        ) -> Result<gstreamer::StateChangeSuccess, gstreamer::StateChangeError> {
            let done = self.parent_change_state(change)?;
            if change == gstreamer::StateChange::ReadyToPaused {
                let media = self.media.lock().unwrap().clone();
                if let Some(media) = media {
                    media.lock().source = Some(self.obj().downgrade());
                    media.show();
                }
            }
            Ok(done)
        }
    }

    impl URIHandlerImpl for ServoMediaSourceSrc {
        const URI_TYPE: gstreamer::URIType = gstreamer::URIType::Src;

        fn protocols() -> &'static [&'static str] {
            &["servomediasource"]
        }

        fn uri(&self) -> Option<String> {
            Some("servomediasource://".to_owned())
        }

        fn set_uri(&self, _: &str) -> Result<(), glib::Error> {
            Ok(())
        }
    }
}

glib::wrapper! {
    pub struct ServoMediaSourceSrc(ObjectSubclass<imp::ServoMediaSourceSrc>)
        @extends gstreamer::Bin, gstreamer::Element, gstreamer::Object, @implements gstreamer::URIHandler;
}

impl ServoMediaSourceSrc {
    fn show(&self, inputs: Vec<(gstreamer_app::AppSrc, gstreamer::Stream)>) {
        // Every input tells of all the streams from its first event on. Else the player hears of one after the other, picks
        // the first alone, and depending on the moment it stays at that.
        let group = gstreamer::GroupId::next();
        let all = gstreamer::StreamCollection::builder(None)
            .streams(inputs.iter().map(|(_, stream)| stream.clone()))
            .build();
        let (inputs, streams): (Vec<_>, Vec<_>) = inputs.into_iter().unzip();
        for (n, (input, stream)) in inputs.iter().zip(streams).enumerate() {
            if self.add(input).is_err() {
                return;
            }
            let (Some(target), Some(template)) =
                (input.static_pad("src"), self.pad_template("src_%u"))
            else {
                return;
            };
            let (all, told) = (all.clone(), AtomicBool::new(false));
            target.add_probe(
                gstreamer::PadProbeType::EVENT_DOWNSTREAM,
                move |pad, info| {
                    let kind = info.event().map(|event| event.type_());
                    if kind == Some(gstreamer::EventType::StreamStart) {
                        let id = stream.stream_id().unwrap_or_default();
                        let start = gstreamer::event::StreamStart::builder(&id)
                            .group_id(group)
                            .stream(stream.clone())
                            .build();
                        info.data = Some(gstreamer::PadProbeData::Event(start));
                    } else if kind == Some(gstreamer::EventType::Caps)
                        && !told.swap(true, Ordering::Relaxed)
                    {
                        pad.push_event(gstreamer::event::StreamCollection::new(&all));
                    }
                    gstreamer::PadProbeReturn::Ok
                },
            );
            let (all, last) = (inputs.clone(), self.imp().seek.clone());
            let Ok(ghost) =
                gstreamer::GhostPad::builder_from_template_with_target(&template, &target)
            else {
                return;
            };
            let ghost = ghost
                .name(format!("src_{n}"))
                .event_function(move |pad, parent, event| {
                    if event.type_() != gstreamer::EventType::Seek {
                        return gstreamer::Pad::event_default(pad, parent, event);
                    }
                    // The player tells one input, sometimes more; each has to move, once.
                    if last.lock().unwrap().replace(event.seqnum()) == Some(event.seqnum()) {
                        return true;
                    }
                    let mut ok = true;
                    for pad in all.iter().filter_map(|input| input.static_pad("src")) {
                        ok &= pad.send_event(event.clone());
                    }
                    ok
                })
                .build();
            let _ = ghost.set_active(true);
            let _ = self.add_pad(&ghost);
            let _ = input.sync_state_with_parent();
        }
        self.no_more_pads();
    }
}

pub fn register_servo_media_source_src() -> Result<(), glib::BoolError> {
    gstreamer::Element::register(
        None,
        "servomediasourcesrc",
        gstreamer::Rank::NONE,
        ServoMediaSourceSrc::static_type(),
    )
}
