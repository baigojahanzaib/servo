/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::Cell;

use dom_struct::dom_struct;
use js::context::JSContext;
use js::rust::HandleObject;
use script_bindings::num::Finite;
use script_bindings::reflector::reflect_dom_object_with_proto;
use servo_media::{ServoMedia, SupportsMediaType};
use stylo_atoms::Atom;
use uuid::Uuid;

use crate::dom::bindings::codegen::Bindings::MediaSourceBinding::{
    EndOfStreamError, MediaSourceMethods, MediaSourceReadyState,
};
use crate::dom::bindings::error::{Error, ErrorResult, Fallible};
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::{Dom, DomRoot};
use crate::dom::bindings::str::DOMString;
use crate::dom::bindings::refcounted::Trusted;
use crate::dom::event::{Event, EventBubbles, EventCancelable};
use crate::dom::eventtarget::EventTarget;
use crate::dom::media::core::{MediaSourceCore, register_core};
use crate::dom::media::sourcebuffer::SourceBuffer;
use crate::dom::media::sourcebufferlist::SourceBufferList;
use crate::dom::globalscope::GlobalScope;
use std::sync::Arc;

#[dom_struct]
pub(crate) struct MediaSource {
    eventtarget: EventTarget,
    ready_state: Cell<MediaSourceReadyState>,
    /// Ended-ness survives the detach/attach of a rebuild-driven re-attach:
    /// detaching resets the state to Closed, which would otherwise erase the
    /// page's endOfStream declaration before the re-attach replay can
    /// re-signal EOS into the fresh pipeline (loop iteration two starves).
    ended_through_detach: Cell<bool>,
    source_buffers: Dom<SourceBufferList>,
    active_source_buffers: Dom<SourceBufferList>,
    duration: Cell<f64>,
    #[no_trace]
    id: Uuid,
    next_track_id: Cell<u64>,
    /// Lazily-created handle object for this source (spec: each MediaSource
    /// has exactly one, created on first access).
    handle: script_bindings::cell::DomRefCell<Option<Dom<crate::dom::media::mediasourcehandle::MediaSourceHandle>>>,
    media_element: script_bindings::cell::DomRefCell<Option<Dom<crate::dom::html::embedded_content::htmlmediaelement::HTMLMediaElement>>>,
    /// Cross-thread shared state for MSE-in-workers: when this object lives
    /// in a worker, the attaching media element reaches the player through
    /// the core rather than the thread-affine element reference.
    #[no_trace]
    #[ignore_malloc_size_of = "cross-thread shared core, Arc-owned"]
    core: Arc<MediaSourceCore>,
}

impl MediaSource {
    /// Per the MSE spec's append algorithm, appending to a SourceBuffer whose
    /// MediaSource is `ended` transitions it back to `open` — post-EOS
    /// continuation (ad transitions, playlist concatenation) must not leave
    /// the source permanently rejecting appends (rank-4, sec1zt609).
    pub(crate) fn resequence_track(&self, track: u64) {
        if let Some(ref element) = *self.media_element.borrow() {
            element.resequence_media_source_track(track);
            return;
        }
        self.core.resequence_track(track);
    }

    /// Mark a source buffer active once an initialization segment has been
    /// appended. Keep the active list ordered like sourceBuffers: player
    /// libraries use activeSourceBuffers both for membership and ordering.
    pub(crate) fn activate_source_buffer(&self, buffer: &SourceBuffer) {
        if self.active_source_buffers.contains(buffer) {
            return;
        }
        let source_position = self
            .source_buffers
            .position(buffer)
            .unwrap_or(usize::MAX);
        let mut insertion = self.active_source_buffers.len();
        for index in 0..self.active_source_buffers.len() {
            let existing_position = self
                .active_source_buffers
                .get(index)
                .and_then(|existing| self.source_buffers.position(&existing))
                .unwrap_or(usize::MAX);
            if existing_position > source_position {
                insertion = index;
                break;
            }
        }
        self.active_source_buffers.insert(insertion, buffer);
        self.queue_active_source_buffers_event(true);
    }

    fn queue_active_source_buffers_event(&self, added: bool) {
        let list = Trusted::new(&*self.active_source_buffers);
        self.global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(mse_active_source_buffers_event: move |cx| {
                let list = list.root();
                let name = if added {
                    Atom::from("addsourcebuffer")
                } else {
                    Atom::from("removesourcebuffer")
                };
                let event = Event::new(
                    cx,
                    &list.global(),
                    name,
                    EventBubbles::DoesNotBubble,
                    EventCancelable::NotCancelable,
                );
                event.upcast::<Event>().fire(cx, list.upcast());
            }));
    }

    pub(crate) fn reopen_if_ended(&self) {
        if self.ready_state.get() == MediaSourceReadyState::Ended {
            eprintln!("[mse] mediasource Ended -> Open on append");
            self.ready_state.set(MediaSourceReadyState::Open);
        }
    }

    fn new_inherited(
        source_buffers: &SourceBufferList,
        active_source_buffers: &SourceBufferList,
    ) -> MediaSource {
        let id = Uuid::new_v4();
        MediaSource {
            eventtarget: EventTarget::new_inherited(),
            ready_state: Cell::new(MediaSourceReadyState::Closed),
            ended_through_detach: Cell::new(false),
            source_buffers: Dom::from_ref(source_buffers),
            active_source_buffers: Dom::from_ref(active_source_buffers),
            duration: Cell::new(f64::NAN),
            id,
            next_track_id: Cell::new(0),
            media_element: script_bindings::cell::DomRefCell::new(None),
            handle: script_bindings::cell::DomRefCell::new(None),
            core: Arc::new(MediaSourceCore::new(id)),
        }
    }

    pub(crate) fn new(
        cx: &mut JSContext,
        global: &GlobalScope,
        proto: Option<HandleObject>,
    ) -> DomRoot<MediaSource> {
        let source_buffers = SourceBufferList::new(cx, global);
        let active_source_buffers = SourceBufferList::new(cx, global);
        let ms = reflect_dom_object_with_proto(
            cx,
            Box::new(MediaSource::new_inherited(&source_buffers, &active_source_buffers)),
            global,
            proto,
        );
        let handle = crate::dom::media::mediasourcehandle::MediaSourceHandle::new(
            cx,
            global,
            ms.core.clone(),
        );
        *ms.handle.borrow_mut() = Some(Dom::from_ref(&*handle));
        register_core(&ms.core);
        *ms.core.owner_task_source.lock().unwrap() = Some(
            global
                .task_manager()
                .media_element_task_source()
                .to_sendable(),
        );
        // Register in the owning globalscope at construction so cross-thread
        // control tasks can look the object up by id (the blob-URL registry
        // doubles as the per-global MediaSource index).
        global.register_media_source(ms.url_id(), &ms);
        ms
    }
}

impl MediaSource {
    pub(crate) fn url_id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn core(&self) -> Arc<MediaSourceCore> {
        self.core.clone()
    }

    /// Mirror the merged buffered ranges into the shared core so the element
    /// thread can advance readyState without touching worker DOM state.
    pub(crate) fn mirror_buffered_to_core(&self) {
        let mut ranges = Vec::new();
        self.source_buffers.for_each_buffer(|sb| {
            ranges.extend_from_slice(&sb.buffered_ranges());
        });
        self.core.set_buffered_ranges(ranges);
    }

    pub(crate) fn set_media_element(&self, element: &crate::dom::html::embedded_content::htmlmediaelement::HTMLMediaElement) {
        *self.media_element.borrow_mut() = Some(Dom::from_ref(element));
    }

    pub(crate) fn clear_media_element(&self) {
        self.media_element.borrow_mut().take();
    }

    /// Route appended bytes into the attached element's push player.
    /// Returns false when nothing is attached (bytes are dropped).
    pub(crate) fn push_appended_data(&self, track: u64, bytes: Vec<u8>) -> bool {
        if let Some(ref element) = *self.media_element.borrow() {
            return element.push_media_source_data(track, self.source_buffers.len() as u64, bytes);
        }
        self.core.push_data(track, self.source_buffers.len() as u64, bytes)
    }

    pub(crate) fn set_stream_shift(&self, shift: f64) {
        if let Some(ref element) = *self.media_element.borrow() {
            element.set_mse_stream_shift(shift);
            return;
        }
        self.core.push_stream_shift(shift);
    }

    pub(crate) fn signal_end_of_stream(&self) {
        if let Some(ref element) = *self.media_element.borrow() {
            element.push_media_source_eos();
            return;
        }
        self.core.end_of_stream();
    }

    /// Re-signal end-of-stream after a seek refeed completes. The refeed
    /// machinery re-pushes retained media into a pipeline whose EOS
    /// terminality was flush-reset by the first post-EOS push, so a stream
    /// that declared endOfStream before the seek otherwise never re-receives
    /// it: the tail never drains, playback_end never fires, and the element
    /// starves frozen near the end with paused=false — fatally, loop
    /// restarts never chain past the first iteration (measured on an 8s
    /// looping fmp4 clip: iteration two stalls at t=7.9, rs drops to 2).
    /// The eos_marker job serializes through the same worker queue as the
    /// refeed pushes, so ordering is preserved. Multi-buffer sources gate on
    /// every buffer's queue having drained.
    pub(crate) fn is_ended(&self) -> bool {
        self.ready_state.get() == MediaSourceReadyState::Ended
    }

    pub(crate) fn resignal_eos_if_refeeds_complete(&self) {
        if self.ready_state.get() != MediaSourceReadyState::Ended {
            return;
        }
        let mut any_pending = false;
        self.source_buffers.for_each_buffer(|sb| {
            if sb.refeed_pending() {
                any_pending = true;
            }
        });
        if !any_pending {
            eprintln!("[mse] re-signalling EOS after seek refeed completion");
            self.signal_end_of_stream();
        }
    }

    /// Merged buffered ranges across all source buffers (union).
    /// Seek fan-out: every SourceBuffer clears its buffered index and arms
    /// init re-feed. See SourceBuffer::handle_seek.
    pub(crate) fn notify_seek(&self, target: f64) {
        self.notify_seek_from(target, target);
    }

    /// `pre_seek_pos` is the media position playback was at when the seek
    /// fired — the continuation point the refed stream must carry forward.
    /// Callers that don't know it pass `target` (degenerate, shift-only).
    pub(crate) fn notify_seek_from(&self, target: f64, pre_seek_pos: f64) {
        self.source_buffers.for_each_buffer(|sb| {
            sb.handle_seek_from(target, pre_seek_pos);
        });
    }

    pub(crate) fn buffered_value(&self) -> crate::dom::timeranges::TimeRangesContainer {
        let mut merged = crate::dom::timeranges::TimeRangesContainer::default();
        self.source_buffers.for_each_buffer(|sb| {
            for &(start, end) in &sb.buffered_ranges() {
                let _ = merged.add(start, end);
            }
        });
        merged
    }

    pub(crate) fn duration_value(&self) -> f64 {
        let explicit = self.duration.get();
        // NaN means unset; Infinity is a valid explicit duration (live streams
        // per spec) and must propagate rather than fall through to derivation.
        if !explicit.is_nan() {
            return explicit;
        }
        // Per spec duration tracking: absent an explicit duration, the media
        // duration follows the greatest buffered end time across buffers.
        let mut max_end = 0.0f64;
        let mut any = false;
        self.source_buffers.for_each_buffer(|sb| {
            for &(_start, end) in &sb.buffered_ranges() {
                any = true;
                if end > max_end {
                    max_end = end;
                }
            }
        });
        if any { max_end } else { f64::NAN }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.ready_state.get() != MediaSourceReadyState::Closed
    }

    /// Attachment steps, per <https://w3c.github.io/media-source/#mediasource-attach>:
    /// the readyState transitions to open and a sourceopen event is queued.
    pub(crate) fn attach_to_media_element(&self) {
        if self.ready_state.get() == MediaSourceReadyState::Open {
            return;
        }
        let was_ended = self.ready_state.get() == MediaSourceReadyState::Ended ||
            self.ended_through_detach.replace(false);
        self.ready_state.set(MediaSourceReadyState::Open);
        self.queue_simple_event(Atom::from("sourceopen"));
        // Re-attach replay (sec-media-loop): when the media element rebuilds
        // its pipeline (the MSE loop-restart path), the source buffers still
        // retain every fragment script-side but the fresh demuxer has nothing.
        // Re-running the refeed machinery replays the retained stream into the
        // new pipeline — a fresh qtdemux parses init+media cleanly by
        // construction, which none of the in-place seek resets can achieve in
        // a post-terminal-EOS pipeline. First attach is a no-op: nothing
        // retained yet.
        let mut replayed = false;
        self.source_buffers.for_each_buffer(|sb| {
            if !sb.retained_is_empty() {
                eprintln!("[mse] re-attach replay: refeeding retained fragments");
                sb.force_init_refeed();
                sb.handle_seek_from(0.0, 0.0);
                replayed = true;
            }
        });
        // The rebuild re-attachment above re-opens the source, but a loop
        // restart must preserve the ended-ness the page declared: without it
        // the refeed completion never re-signals EOS (the resignal gates on
        // the Ended state), playback_end never refires, and iteration two
        // starves frozen at the tail. The internal refeed pushes do not gate
        // on readyState, so restoring Ended here is safe for them.
        if replayed && was_ended {
            self.ready_state.set(MediaSourceReadyState::Ended);
        }
    }

    /// Detachment steps: readyState transitions to closed, sourceclose is queued.
    pub(crate) fn detach_from_media_element(&self) {
        if self.ready_state.get() == MediaSourceReadyState::Closed {
            return;
        }
        if self.ready_state.get() == MediaSourceReadyState::Ended {
            self.ended_through_detach.set(true);
        }
        self.ready_state.set(MediaSourceReadyState::Closed);
        self.queue_simple_event(Atom::from("sourceclose"));
    }

    fn queue_simple_event(&self, name: Atom) {
        let this = Trusted::new(self);
        self.global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(mse_simple_event: move |cx| {
                let this = this.root();
                let event = Event::new(
                    cx,
                    &this.global(),
                    name.clone(),
                    EventBubbles::DoesNotBubble,
                    EventCancelable::NotCancelable,
                );
                event.upcast::<Event>().fire(cx, this.upcast());
            }));
    }
}

impl MediaSourceMethods<crate::DomTypeHolder> for MediaSource {
    /// <https://w3c.github.io/media-source/#dom-mediasource-constructor>
    fn Constructor(
        cx: &mut JSContext,
        global: &GlobalScope,
        proto: Option<HandleObject>,
    ) -> Fallible<DomRoot<MediaSource>> {
        Ok(MediaSource::new(cx, global, proto))
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-istypesupported>
    fn IsTypeSupported(_global: &GlobalScope, type_: DOMString) -> bool {
        // The honest answer is whatever the machine can decode: consult the
        // real backend registry (gstreamer caps) rather than a static table.
        !type_.str().is_empty() &&
            !matches!(
                ServoMedia::get().can_play_type(&type_.str()),
                SupportsMediaType::No
            )
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-handle>
    fn Handle(&self) -> DomRoot<crate::dom::media::mediasourcehandle::MediaSourceHandle> {
        DomRoot::from_ref(&**self.handle.borrow().as_ref().expect("created at construction"))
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
    fn ReadyState(&self) -> MediaSourceReadyState {
        self.ready_state.get()
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-duration>
    fn GetDuration(&self) -> Fallible<f64> {
        Ok(self.duration.get())
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-duration>
    fn SetDuration(&self, value: f64) -> ErrorResult {
        if self.ready_state.get() != MediaSourceReadyState::Open {
            return Err(Error::InvalidState(None));
        }
        self.duration.set(value);
        self.core.set_duration(value);
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-addsourcebuffer>
    fn AddSourceBuffer(&self, cx: &mut JSContext, type_: DOMString) -> Fallible<DomRoot<SourceBuffer>> {
        if self.ready_state.get() != MediaSourceReadyState::Open {
            return Err(Error::InvalidState(None));
        }
        if !Self::IsTypeSupported(&self.global(), type_.clone()) {
            return Err(Error::NotSupported(None));
        }
        let track = self.next_track_id.get();
        self.next_track_id.set(track + 1);
        let buffer = SourceBuffer::new(cx, &self.global(), type_);
        buffer.set_track_id(track);
        buffer.set_media_source(self);
        self.source_buffers.add(&buffer);
        Ok(buffer)
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-removesourcebuffer>
    fn RemoveSourceBuffer(&self, source_buffer: &SourceBuffer) -> Fallible<()> {
        let was_active = self.active_source_buffers.contains(source_buffer);
        self.source_buffers.remove(source_buffer);
        self.active_source_buffers.remove(source_buffer);
        if was_active {
            self.queue_active_source_buffers_event(false);
        }
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-endofstream>
    fn EndOfStream(&self, _error: Option<EndOfStreamError>) -> Fallible<()> {
        if self.ready_state.get() != MediaSourceReadyState::Open {
            return Err(Error::InvalidState(None));
        }
        self.ready_state.set(MediaSourceReadyState::Ended);
        self.signal_end_of_stream();
        Ok(())
    }


    /// <https://w3c.github.io/media-source/#dom-mediasource-setliveseekablerange>
    fn SetLiveSeekableRange(&self, _start: Finite<f64>, _end: Finite<f64>) -> Fallible<()> {
        if self.ready_state.get() != MediaSourceReadyState::Open {
            return Err(Error::InvalidState(None));
        }
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-mediasource-clearliveseekablerange>
    fn ClearLiveSeekableRange(&self) -> Fallible<()> {
        if self.ready_state.get() != MediaSourceReadyState::Open {
            return Err(Error::InvalidState(None));
        }
        Ok(())
    }

    event_handler!(sourceopen, GetOnsourceopen, SetOnsourceopen);
    event_handler!(sourceended, GetOnsourceended, SetOnsourceended);
    event_handler!(sourceclose, GetOnsourceclose, SetOnsourceclose);
}
