/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! meowrust: see `mediasource.rs`.

use std::cell::Cell;
use std::sync::Arc;

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::reflect_dom_object;
use servo_media::player::source_buffer::{SourceBuffer as PlayerBuffer, SourceInit};
use stylo_atoms::Atom;

use crate::dom::bindings::buffer_source::get_buffer_source_copy;
use crate::dom::bindings::codegen::Bindings::MediaSourceBinding::{EndOfStreamError, ReadyState};
use crate::dom::bindings::codegen::Bindings::SourceBufferBinding::{
    AppendMode, SourceBufferMethods,
};
use crate::dom::bindings::codegen::UnionTypes::ArrayBufferViewOrArrayBuffer;
use crate::dom::bindings::error::{Error, ErrorResult, Fallible};
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::num::Finite;
use crate::dom::bindings::refcounted::Trusted;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::{DomRoot, MutNullableDom};
use crate::dom::bindings::str::DOMString;
use crate::dom::eventtarget::EventTarget;
use crate::dom::media::mediasource::{MediaSource, invalid_state};
use crate::dom::timeranges::{TimeRanges, TimeRangesContainer};

/// <https://w3c.github.io/media-source/#sourcebuffer>
#[dom_struct]
pub(crate) struct SourceBuffer {
    eventtarget: EventTarget,
    /// Unset once the page has taken the buffer away.
    media_source: MutNullableDom<MediaSource>,
    /// The frames are here.
    #[no_trace]
    #[ignore_malloc_size_of = "servo_media"]
    buffer: Arc<dyn PlayerBuffer>,
    mode: Cell<AppendMode>,
    updating: Cell<bool>,
    timestamp_offset: Cell<f64>,
    append_window_start: Cell<f64>,
    append_window_end: Cell<f64>,
    /// Counts what was aborted, so that a task which still comes knows that it is not wanted any more.
    generation: Cell<u32>,
    /// What the first bytes said.
    #[no_trace]
    #[ignore_malloc_size_of = "servo_media"]
    init: DomRefCell<Option<SourceInit>>,
}

impl SourceBuffer {
    pub(crate) fn new(
        cx: &mut JSContext,
        media_source: &MediaSource,
        buffer: Arc<dyn PlayerBuffer>,
    ) -> DomRoot<SourceBuffer> {
        let source_buffer = SourceBuffer {
            eventtarget: EventTarget::new_inherited(),
            media_source: MutNullableDom::new(Some(media_source)),
            buffer,
            mode: Cell::new(AppendMode::Segments),
            updating: Cell::new(false),
            timestamp_offset: Cell::new(0.),
            append_window_start: Cell::new(0.),
            append_window_end: Cell::new(f64::INFINITY),
            generation: Cell::new(0),
            init: DomRefCell::new(None),
        };
        reflect_dom_object(cx, Box::new(source_buffer), &*media_source.global())
    }

    pub(crate) fn updating(&self) -> bool {
        self.updating.get()
    }

    pub(crate) fn init(&self) -> Option<SourceInit> {
        self.init.borrow().clone()
    }

    pub(crate) fn buffered(&self) -> TimeRangesContainer {
        let mut ranges = TimeRangesContainer::default();
        for range in self.buffer.buffered() {
            let _ = ranges.add(range.start, range.end);
        }
        ranges
    }

    pub(crate) fn highest(&self) -> Option<(f64, f64)> {
        self.buffer.highest()
    }

    pub(crate) fn detach(&self) {
        self.abort_update();
        self.buffer.detach();
        self.media_source.set(None);
    }

    /// The steps for "If the updating attribute equals true" of `abort()` and `removeSourceBuffer()`.
    fn abort_update(&self) {
        if self.updating.get() {
            self.generation.set(self.generation.get().wrapping_add(1));
            self.updating.set(false);
            self.queue_event("abort");
            self.queue_event("updateend");
        }
    }

    fn require_attached(&self) -> Fallible<DomRoot<MediaSource>> {
        self.media_source
            .get()
            .ok_or_else(|| invalid_state("The source buffer has been removed"))
    }

    /// What nearly every method asks for first.
    fn require_idle(&self) -> Fallible<DomRoot<MediaSource>> {
        let media_source = self.require_attached()?;
        if self.updating.get() {
            return Err(invalid_state("The source buffer is still updating"));
        }
        Ok(media_source)
    }

    fn require_no_open_segment(&self) -> ErrorResult {
        if self.buffer.is_inside_segment() {
            return Err(invalid_state("A media segment is still being parsed"));
        }
        Ok(())
    }

    /// Sets `updating`, and does the work in a task, unless it is aborted before.
    fn update(&self, work: impl FnOnce(&SourceBuffer, &mut JSContext) -> bool + Send + 'static) {
        self.updating.set(true);
        let this = Trusted::new(self);
        let generation = self.generation.get();
        self.global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(update_source_buffer: move |cx| {
                let this = this.root();
                if generation != this.generation.get() {
                    return;
                }
                this.upcast::<EventTarget>().fire_event(cx, Atom::from("updatestart"));
                // The page may have aborted it in there.
                if generation != this.generation.get() || !work(&this, cx) {
                    return;
                }
                if let Some(media_source) = this.media_source.get() {
                    media_source.buffered_changed(cx);
                }
                this.updating.set(false);
                this.queue_event("update");
                this.queue_event("updateend");
            }));
    }

    /// <https://w3c.github.io/media-source/#sourcebuffer-append-error>
    fn append_error(&self, cx: &mut JSContext) {
        self.buffer.reset_parser();
        self.updating.set(false);
        self.queue_event("error");
        self.queue_event("updateend");
        if let Some(media_source) = self.media_source.get() {
            media_source.end(cx, Some(EndOfStreamError::Decode));
        }
    }

    fn queue_event(&self, name: &'static str) {
        let this = Trusted::new(self);
        self.global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(fire_source_buffer_event: move |cx| {
                let this = this.root();
                this.upcast::<EventTarget>().fire_event(cx, Atom::from(name));
            }));
    }
}

impl SourceBufferMethods<crate::DomTypeHolder> for SourceBuffer {
    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-mode>
    fn Mode(&self) -> AppendMode {
        self.mode.get()
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-mode>
    fn SetMode(&self, value: AppendMode) -> ErrorResult {
        let media_source = self.require_idle()?;
        media_source.reopen();
        self.require_no_open_segment()?;
        self.timestamp_offset.set(self.buffer.offset());
        self.buffer.set_sequence(value == AppendMode::Sequence);
        self.mode.set(value);
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-updating>
    fn Updating(&self) -> bool {
        self.updating.get()
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-buffered>
    fn GetBuffered(&self, cx: &mut JSContext) -> Fallible<DomRoot<TimeRanges>> {
        self.require_attached()?;
        Ok(TimeRanges::new(
            cx,
            self.global().as_window(),
            self.buffered(),
        ))
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-timestampoffset>
    fn TimestampOffset(&self) -> Finite<f64> {
        // In "sequence" mode the frames move it. Else exactly what the page has set, not rounded.
        Finite::wrap(match self.mode.get() {
            AppendMode::Segments => self.timestamp_offset.get(),
            AppendMode::Sequence => self.buffer.offset(),
        })
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-timestampoffset>
    fn SetTimestampOffset(&self, value: Finite<f64>) -> ErrorResult {
        let media_source = self.require_idle()?;
        media_source.reopen();
        self.require_no_open_segment()?;
        self.timestamp_offset.set(*value);
        self.buffer.set_offset(*value);
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-appendwindowstart>
    fn AppendWindowStart(&self) -> Finite<f64> {
        Finite::wrap(self.append_window_start.get())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-appendwindowstart>
    fn SetAppendWindowStart(&self, value: Finite<f64>) -> ErrorResult {
        self.require_idle()?;
        if *value < 0. || *value >= self.append_window_end.get() {
            return Err(Error::Type(
                c"The append window start is out of range".to_owned(),
            ));
        }
        self.append_window_start.set(*value);
        self.buffer.set_window(*value, self.append_window_end.get());
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-appendwindowend>
    fn AppendWindowEnd(&self) -> f64 {
        self.append_window_end.get()
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-appendwindowend>
    fn SetAppendWindowEnd(&self, value: f64) -> ErrorResult {
        self.require_idle()?;
        if value.is_nan() || value <= self.append_window_start.get() {
            return Err(Error::Type(
                c"The append window end is out of range".to_owned(),
            ));
        }
        self.append_window_end.set(value);
        self.buffer
            .set_window(self.append_window_start.get(), value);
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-appendbuffer>
    fn AppendBuffer(&self, data: ArrayBufferViewOrArrayBuffer) -> ErrorResult {
        let media_source = self.require_idle()?;
        let media_element = media_source.media_element();
        if media_element
            .as_ref()
            .is_some_and(|element| element.in_error_state())
        {
            return Err(invalid_state("The media element is in an error state"));
        }
        media_source.reopen();
        let bytes = match &data {
            ArrayBufferViewOrArrayBuffer::ArrayBufferView(view) => {
                get_buffer_source_copy(view.into())
            },
            ArrayBufferViewOrArrayBuffer::ArrayBuffer(buffer) => {
                get_buffer_source_copy(buffer.into())
            },
        };
        let position = media_element.map_or(0., |element| element.media_source_position());
        if !self.buffer.make_room(position, bytes.len()) {
            return Err(Error::QuotaExceeded {
                quota: None,
                requested: None,
            });
        }
        self.update(move |this, cx| {
            match this.buffer.append(&bytes) {
                Ok(None) => {},
                Ok(Some(init)) => {
                    let duration = init.duration;
                    *this.init.borrow_mut() = Some(init);
                    if let Some(media_source) = this.media_source.get() {
                        media_source.first_bytes_received(cx, duration);
                    }
                },
                Err(_) => {
                    this.append_error(cx);
                    return false;
                },
            }
            true
        });
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-abort>
    fn Abort(&self) -> ErrorResult {
        let media_source = self.require_attached()?;
        if media_source.ready_state() != ReadyState::Open {
            return Err(invalid_state("The media source is not open"));
        }
        self.abort_update();
        self.buffer.reset_parser();
        self.append_window_start.set(0.);
        self.append_window_end.set(f64::INFINITY);
        self.buffer.set_window(0., f64::INFINITY);
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-changetype>
    fn ChangeType(&self, type_: DOMString) -> ErrorResult {
        if type_.is_empty() {
            return Err(Error::Type(c"The type must not be empty".to_owned()));
        }
        let media_source = self.require_idle()?;
        if !MediaSource::is_type_supported(&type_.str()) {
            return Err(Error::NotSupported(Some(format!(
                "The type \"{type_}\" is not supported"
            ))));
        }
        media_source.reopen();
        self.buffer.change_type(&type_.str());
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-remove>
    fn Remove(&self, start: Finite<f64>, end: f64) -> ErrorResult {
        let media_source = self.require_idle()?;
        let start = *start;
        let duration = media_source.duration();
        if duration.is_nan() || start < 0. || start > duration || end.is_nan() || end <= start {
            return Err(Error::Type(c"The range is not in the media".to_owned()));
        }
        media_source.reopen();
        self.update(move |this, _| {
            this.buffer.remove(start, end);
            true
        });
        Ok(())
    }

    // <https://w3c.github.io/media-source/#dom-sourcebuffer-onupdatestart>
    event_handler!(updatestart, GetOnupdatestart, SetOnupdatestart);

    // <https://w3c.github.io/media-source/#dom-sourcebuffer-onupdate>
    event_handler!(update, GetOnupdate, SetOnupdate);

    // <https://w3c.github.io/media-source/#dom-sourcebuffer-onupdateend>
    event_handler!(updateend, GetOnupdateend, SetOnupdateend);

    // <https://w3c.github.io/media-source/#dom-sourcebuffer-onerror>
    event_handler!(error, GetOnerror, SetOnerror);

    // <https://w3c.github.io/media-source/#dom-sourcebuffer-onabort>
    event_handler!(abort, GetOnabort, SetOnabort);
}
