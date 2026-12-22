/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! meowrust: Media Source Extensions. After Servo's PR 47269, with more than one buffer, seeks, and frames that can be
//! replaced: see `media_source.rs` in `servo-media-gstreamer`.

use std::cell::Cell;
use std::ops::Range;
use std::time::Duration;

use dom_struct::dom_struct;
use js::context::JSContext;
use js::rust::HandleObject;
use mime::Mime;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::reflect_dom_object_with_proto;
use servo_media::player::metadata::Metadata;
use servo_media::{ServoMedia, SupportsMediaType};
use stylo_atoms::Atom;

use crate::dom::bindings::codegen::Bindings::MediaSourceBinding::{
    EndOfStreamError, MediaSourceMethods, ReadyState,
};
use crate::dom::bindings::error::{Error, ErrorResult, Fallible};
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::num::Finite;
use crate::dom::bindings::refcounted::Trusted;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::{Dom, DomRoot, MutNullableDom};
use crate::dom::bindings::str::DOMString;
use crate::dom::eventtarget::EventTarget;
use crate::dom::globalscope::GlobalScope;
use crate::dom::html::htmlmediaelement::HTMLMediaElement;
use crate::dom::media::sourcebuffer::SourceBuffer;
use crate::dom::media::sourcebufferlist::SourceBufferList;
use crate::dom::timeranges::TimeRangesContainer;
use crate::dom::window::Window;

/// <https://w3c.github.io/media-source/#mediasource>
#[dom_struct]
pub(crate) struct MediaSource {
    eventtarget: EventTarget,
    source_buffers: Dom<SourceBufferList>,
    active_source_buffers: Dom<SourceBufferList>,
    ready_state: Cell<ReadyState>,
    duration: Cell<f64>,
    media_element: MutNullableDom<HTMLMediaElement>,
    #[no_trace]
    live_seekable_range: DomRefCell<Option<Range<f64>>>,
}

pub(crate) fn invalid_state(what: &str) -> Error {
    Error::InvalidState(Some(what.into()))
}

impl MediaSource {
    fn new(
        cx: &mut JSContext,
        global: &GlobalScope,
        proto: Option<HandleObject>,
    ) -> DomRoot<MediaSource> {
        let window = global.as_window();
        let source_buffers = SourceBufferList::new(cx, window);
        let active_source_buffers = SourceBufferList::new(cx, window);
        let source = MediaSource {
            eventtarget: EventTarget::new_inherited(),
            source_buffers: Dom::from_ref(&*source_buffers),
            active_source_buffers: Dom::from_ref(&*active_source_buffers),
            ready_state: Cell::new(ReadyState::Closed),
            duration: Cell::new(f64::NAN),
            media_element: Default::default(),
            live_seekable_range: DomRefCell::new(None),
        };
        reflect_dom_object_with_proto(cx, Box::new(source), global, proto)
    }

    pub(crate) fn ready_state(&self) -> ReadyState {
        self.ready_state.get()
    }

    pub(crate) fn duration(&self) -> f64 {
        self.duration.get()
    }

    pub(crate) fn media_element(&self) -> Option<DomRoot<HTMLMediaElement>> {
        self.media_element.get()
    }

    /// <https://w3c.github.io/media-source/#dfn-attaching-to-a-media-element>, from the step on that opens it.
    pub(crate) fn attach(&self, media_element: &HTMLMediaElement) -> bool {
        if self.ready_state.get() != ReadyState::Closed {
            return false;
        }
        self.media_element.set(Some(media_element));
        self.ready_state.set(ReadyState::Open);
        self.queue_event("sourceopen");
        true
    }

    /// <https://w3c.github.io/media-source/#dfn-detaching-from-a-media-element>
    pub(crate) fn detach(&self) {
        self.ready_state.set(ReadyState::Closed);
        self.duration.set(f64::NAN);
        self.active_source_buffers.update(&[]);
        for source_buffer in self.source_buffers.buffers() {
            source_buffer.detach();
        }
        self.source_buffers.update(&[]);
        self.media_element.set(None);
        self.queue_event("sourceclose");
    }

    /// The end of the last frame of all, and the start of the last one.
    fn highest(&self) -> Option<(f64, f64)> {
        let buffers = self.source_buffers.buffers();
        let all = buffers.iter().filter_map(|buffer| buffer.highest());
        all.reduce(|a, b| (a.0.max(b.0), a.1.max(b.1)))
    }

    /// <https://w3c.github.io/media-source/#dfn-duration-change>
    fn change_duration(&self, duration: f64) -> ErrorResult {
        let (mut end, mut start) = (0., 0.);
        if let Some(highest) = self.highest() {
            (end, start) = highest;
        }
        if duration < start {
            return Err(invalid_state(
                "There is media after the new duration: remove it first",
            ));
        }
        let duration = f64::max(duration, end);
        if self.duration.get() != duration {
            self.duration.set(duration);
            if let Some(media_element) = self.media_element.get() {
                media_element.media_source_duration_changed(duration);
            }
        }
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dfn-end-of-stream>
    pub(crate) fn end(&self, cx: &mut JSContext, error: Option<EndOfStreamError>) {
        self.ready_state.set(ReadyState::Ended);
        self.queue_event("sourceended");
        let Some(media_element) = self.media_element.get() else {
            return;
        };
        if let Some(error) = error {
            return media_element.media_source_error(cx, error);
        }
        if let Some((end, _)) = self.highest() {
            // Also down: the duration was a guess until now.
            let _ = self.change_duration(end);
        }
        media_element.media_source_ended(true);
        media_element.media_source_changed(cx);
    }

    /// "If the readyState attribute is in the "ended" state": several methods open it again.
    pub(crate) fn reopen(&self) {
        if self.ready_state.get() == ReadyState::Ended {
            self.ready_state.set(ReadyState::Open);
            self.queue_event("sourceopen");
            if let Some(media_element) = self.media_element.get() {
                media_element.media_source_ended(false);
            }
        }
    }

    /// The first bytes of a buffer have come. <https://w3c.github.io/media-source/#sourcebuffer-init-segment-received>
    pub(crate) fn first_bytes_received(&self, cx: &mut JSContext, duration: Option<f64>) {
        if self.duration.get().is_nan() {
            let _ = self.change_duration(duration.unwrap_or(f64::INFINITY));
        }
        let buffers = self.source_buffers.buffers();
        let ready: Vec<_> = buffers.iter().filter_map(|buffer| buffer.init()).collect();
        let active: Vec<_> = buffers
            .iter()
            .filter(|buffer| buffer.init().is_some())
            .map(|buffer| DomRoot::from_ref(&**buffer))
            .collect();
        self.active_source_buffers.update(&active);
        if ready.len() < buffers.len() {
            return;
        }
        let Some(media_element) = self.media_element.get() else {
            return;
        };
        let tracks = |count: usize| vec![String::new(); count];
        let duration = self.duration.get();
        media_element.media_source_metadata_received(
            cx,
            &Metadata {
                duration: Duration::try_from_secs_f64(duration).ok(),
                width: ready.iter().map(|init| init.width).max().unwrap_or(0),
                height: ready.iter().map(|init| init.height).max().unwrap_or(0),
                format: String::new(),
                is_seekable: true,
                video_tracks: tracks(ready.iter().map(|init| init.video_tracks).sum()),
                audio_tracks: tracks(ready.iter().map(|init| init.audio_tracks).sum()),
                is_live: false,
                title: None,
            },
        );
    }

    /// Called when there is more or less in a buffer.
    pub(crate) fn buffered_changed(&self, cx: &mut JSContext) {
        // "If the media segment contains data beyond the current duration".
        if let Some((end, _)) = self.highest()
            && end > self.duration.get()
        {
            let _ = self.change_duration(end);
        }
        if let Some(media_element) = self.media_element.get() {
            media_element.media_source_changed(cx);
        }
    }

    fn is_updating(&self) -> bool {
        let buffers = self.source_buffers.buffers();
        buffers.iter().any(|source_buffer| source_buffer.updating())
    }

    fn require_open(&self) -> ErrorResult {
        if self.ready_state.get() != ReadyState::Open {
            return Err(invalid_state("The media source is not open"));
        }
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-htmlmediaelement-seekable>
    pub(crate) fn seekable(&self) -> TimeRangesContainer {
        let mut ranges = TimeRangesContainer::default();
        let duration = self.duration.get();
        if duration.is_finite() {
            let _ = ranges.add(0., duration);
        } else if duration.is_infinite() {
            let buffered = self.buffered();
            let live = self.live_seekable_range.borrow();
            let (start, end) = match (live.as_ref(), buffered.bounds()) {
                (Some(live), Some((start, end))) => (live.start.min(start), live.end.max(end)),
                (Some(live), None) => (live.start, live.end),
                (None, Some((_, end))) => (0., end),
                (None, None) => return ranges,
            };
            let _ = ranges.add(start, end);
        }
        ranges
    }

    /// Where every buffer has something. <https://w3c.github.io/media-source/#dom-htmlmediaelement-buffered>
    pub(crate) fn buffered(&self) -> TimeRangesContainer {
        let buffers = self.active_source_buffers.buffers();
        let mut all: Vec<_> = buffers.iter().map(|buffer| buffer.buffered()).collect();
        let end = all.iter().filter_map(|ranges| ranges.bounds());
        let end = end.map(|(_, end)| end).fold(0., f64::max);
        if self.ready_state.get() == ReadyState::Ended {
            for ranges in &mut all {
                if let Some((_, own_end)) = ranges.bounds() {
                    let _ = ranges.add(own_end, end);
                }
            }
        }
        all.into_iter()
            .reduce(|a, b| a.intersection(&b))
            .unwrap_or_default()
    }

    fn queue_event(&self, name: &'static str) {
        let this = Trusted::new(self);
        self.global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(fire_media_source_event: move |cx| {
                let this = this.root();
                this.upcast::<EventTarget>().fire_event(cx, Atom::from(name));
            }));
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-istypesupported>
    pub(crate) fn is_type_supported(type_: &str) -> bool {
        let Ok(mime) = type_.parse::<Mime>() else {
            return false;
        };
        let webm = match mime.subtype().as_str() {
            "mp4" => false,
            "webm" => true,
            _ => return false,
        };
        // Which container a codec can be in; the player knows what it can decode.
        let fits = |codec: &str| {
            let codec = codec.trim().to_ascii_lowercase();
            match codec.split('.').next().unwrap_or_default() {
                "vp8" | "vp9" | "vorbis" => webm,
                "vp09" | "av01" | "opus" | "flac" => true,
                "" => false,
                _ => !webm,
            }
        };
        mime.get_param("codecs")
            .is_some_and(|codecs| codecs.as_str().split(',').all(fits))
            && ServoMedia::get().can_play_type(type_) == SupportsMediaType::Probably
    }
}

impl MediaSourceMethods<crate::DomTypeHolder> for MediaSource {
    /// <https://w3c.github.io/media-source/#dom-mediasource-mediasource>
    fn Constructor(
        cx: &mut JSContext,
        window: &Window,
        proto: Option<HandleObject>,
    ) -> DomRoot<MediaSource> {
        MediaSource::new(cx, &window.global(), proto)
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-sourcebuffers>
    fn SourceBuffers(&self) -> DomRoot<SourceBufferList> {
        DomRoot::from_ref(&*self.source_buffers)
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-activesourcebuffers>
    fn ActiveSourceBuffers(&self) -> DomRoot<SourceBufferList> {
        DomRoot::from_ref(&*self.active_source_buffers)
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-readystate>
    fn ReadyState(&self) -> ReadyState {
        self.ready_state.get()
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-duration>
    fn Duration(&self) -> f64 {
        self.duration.get()
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-duration>
    fn SetDuration(&self, value: f64) -> ErrorResult {
        if value.is_nan() || value < 0. {
            return Err(Error::Type(
                c"The duration must not be negative or NaN".to_owned(),
            ));
        }
        self.require_open()?;
        if self.is_updating() {
            return Err(invalid_state("A source buffer is still updating"));
        }
        self.change_duration(value)
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-canconstructindedicatedworker>
    fn CanConstructInDedicatedWorker(_: &Window) -> bool {
        false
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-addsourcebuffer>
    fn AddSourceBuffer(
        &self,
        cx: &mut JSContext,
        type_: DOMString,
    ) -> Fallible<DomRoot<SourceBuffer>> {
        if type_.is_empty() {
            return Err(Error::Type(c"The type must not be empty".to_owned()));
        }
        if !MediaSource::is_type_supported(&type_.str()) {
            return Err(Error::NotSupported(Some(format!(
                "The type \"{type_}\" is not supported"
            ))));
        }
        self.require_open()?;
        let media_element = self.media_element.get();
        let buffer = media_element.and_then(|element| element.add_source_buffer(&type_.str()));
        // The player takes its tracks once, when every buffer has had its first bytes.
        let Some(buffer) = buffer else {
            return Err(Error::QuotaExceeded {
                quota: None,
                requested: None,
            });
        };
        let source_buffer = SourceBuffer::new(cx, self, buffer);
        self.source_buffers.add(&source_buffer);
        Ok(source_buffer)
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-removesourcebuffer>
    fn RemoveSourceBuffer(&self, cx: &mut JSContext, source_buffer: &SourceBuffer) -> ErrorResult {
        if !self.source_buffers.contains(source_buffer) {
            return Err(Error::NotFound(Some(
                "The source buffer is not in this media source".into(),
            )));
        }
        source_buffer.detach();
        self.active_source_buffers.remove(source_buffer);
        self.source_buffers.remove(source_buffer);
        self.buffered_changed(cx);
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-endofstream>
    fn EndOfStream(&self, cx: &mut JSContext, error: Option<EndOfStreamError>) -> ErrorResult {
        self.require_open()?;
        if self.is_updating() {
            return Err(invalid_state("A source buffer is still updating"));
        }
        self.end(cx, error);
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-setliveseekablerange>
    fn SetLiveSeekableRange(&self, start: Finite<f64>, end: Finite<f64>) -> ErrorResult {
        self.require_open()?;
        if *start < 0. || *start > *end {
            return Err(Error::Type(
                c"The start must not be negative or greater than the end".to_owned(),
            ));
        }
        *self.live_seekable_range.borrow_mut() = Some(*start..*end);
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-clearliveseekablerange>
    fn ClearLiveSeekableRange(&self) -> ErrorResult {
        self.require_open()?;
        *self.live_seekable_range.borrow_mut() = None;
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-istypesupported>
    fn IsTypeSupported(_: &Window, type_: DOMString) -> bool {
        MediaSource::is_type_supported(&type_.str())
    }

    // <https://w3c.github.io/media-source/#dom-mediasource-onsourceopen>
    event_handler!(sourceopen, GetOnsourceopen, SetOnsourceopen);

    // <https://w3c.github.io/media-source/#dom-mediasource-onsourceended>
    event_handler!(sourceended, GetOnsourceended, SetOnsourceended);

    // <https://w3c.github.io/media-source/#dom-mediasource-onsourceclose>
    event_handler!(sourceclose, GetOnsourceclose, SetOnsourceclose);
}
