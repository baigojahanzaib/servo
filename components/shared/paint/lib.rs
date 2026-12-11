/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! The interface to the `paint` crate, which helps to break dependency cycles.

use std::collections::HashMap;
use std::fmt::{Debug, Error, Formatter};

use crossbeam_channel::Sender;
pub use embedder_traits::HIT_TEST_FLAG_NON_PASSIVE_WHEEL;
use embedder_traits::{AnimationState, EventLoopWaker};
use euclid::{Rect, Scale, Size2D};
use log::warn;
use malloc_size_of_derive::MallocSizeOf;
use parking_lot::RwLock;
use rustc_hash::{FxHashMap, FxHashSet};
use servo_base::Epoch;
use servo_base::id::{PainterId, PipelineId, WebViewId};
use smallvec::SmallVec;
use strum::IntoStaticStr;
use style_traits::CSSPixel;
use surfman::{Adapter, Connection};
use webrender_api::{DocumentId, FontInstancePlatformOptions, FontVariation};

pub mod display_list;
pub mod rendering_context;
pub mod viewport_description;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use bitflags::bitflags;
use display_list::PaintDisplayListInfo;
use embedder_traits::ScreenGeometry;
use euclid::default::Size2D as UntypedSize2D;
use profile_traits::mem::{OpaqueSender, ReportsChan};
use serde::{Deserialize, Serialize};
use servo_base::generic_channel::{
    self, GenericCallback, GenericReceiver, GenericSender, GenericSharedMemory, SendError,
};
pub use webrender_api::ExternalImageSource;
use webrender_api::units::{DevicePixel, LayoutTransform, LayoutVector2D, TexelRect};
use webrender_api::{
    BuiltDisplayList, BuiltDisplayListDescriptor, ExternalImage, ExternalImageData,
    ExternalImageHandler, ExternalImageId, ExternalScrollId, FontInstanceFlags, FontInstanceKey,
    FontKey, ImageData, ImageDescriptor, ImageKey, NativeFontHandle,
    PipelineId as WebRenderPipelineId, PropertyBindingKey,
};

use crate::viewport_description::ViewportDescription;

#[derive(Default)]
struct CoalescingImageUpdateState {
    pending: FxHashMap<(PainterId, ImageKey), (ImageDescriptor, SerializableImageData)>,
    /// Count of in-flight ordered (non-coalesced) updates (`AddImage`, epoch-bearing
    /// `UpdateImage`, `UpdateImageForAnimation`) for `(PainterId, ImageKey)` still
    /// queued in the main FIFO paint channel. While > 0, coalesced epoch-less updates
    /// for the same key must wait so they can never overtake earlier ordered updates
    /// (e.g. a canvas `Reset` overtaking an earlier epoch-bearing canvas upload).
    pending_ordered: FxHashMap<(PainterId, ImageKey), usize>,
    wakeup_pending: FxHashSet<PainterId>,
}

/// Per-image-key replacement queue for epoch-less `ImageUpdate::UpdateImage`
/// payloads (e.g. video frames). When production outruns paint consumption,
/// newer frames overwrite and immediately drop superseded payloads for the same
/// `(PainterId, ImageKey)` instead of backing up in unbounded channels.
#[derive(Default)]
pub struct CoalescingImageUpdateQueue {
    state: Mutex<CoalescingImageUpdateState>,
    enqueued_updates: AtomicU64,
    replaced_updates: AtomicU64,
    flushed_updates: AtomicU64,
}

#[derive(Clone, Copy, Debug)]
pub struct CoalescingImageUpdateStats {
    pub enqueued: u64,
    pub replaced: u64,
    pub flushed: u64,
    pub pending_keys: usize,
}


/// FNV-1a 64-bit hash — no new dependencies, fast enough for multi-MB display
/// list buffers (sequential u64 multiply-xor, memory-bandwidth bound).
fn fnv1a64(data: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for chunk in data.chunks(8) {
        let mut buf = [0u8; 8];
        buf[..chunk.len()].copy_from_slice(chunk);
        hash ^= u64::from_le_bytes(buf);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

impl CoalescingImageUpdateQueue {
    /// Intercept an `UpdateImages` batch on the producer/router side.
    ///
    /// Epoch-less `UpdateImage` items are staged per `(PainterId, ImageKey)`
    /// (replacing and dropping any prior unconsumed payload for that key).
    /// Structural updates (`AddImage`, `DeleteImage`, epoch-gated canvas
    /// updates, animation updates) are returned in `passthrough` to preserve
    /// FIFO ordering in the main paint channel.
    ///
    /// Returns `(passthrough, need_wakeup)`.
    pub fn intercept_updates(
        &self,
        painter_id: PainterId,
        updates: SmallVec<[ImageUpdate; 1]>,
    ) -> (SmallVec<[ImageUpdate; 1]>, bool) {
        let mut passthrough = SmallVec::new();
        let mut dropped_payloads: SmallVec<[SerializableImageData; 3]> = SmallVec::new();
        let mut staged_any = false;
        let need_wakeup;

        {
            let mut state = self.state.lock().expect("poisoned");
            for update in updates {
                match update {
                    ImageUpdate::UpdateImage(key, desc, data, None) => {
                        self.enqueued_updates.fetch_add(1, Ordering::Relaxed);
                        if let Some((_, old_data)) =
                            state.pending.insert((painter_id, key), (desc, data))
                        {
                            self.replaced_updates.fetch_add(1, Ordering::Relaxed);
                            dropped_payloads.push(old_data);
                        }
                        staged_any = true;
                    },
                    ImageUpdate::AddImage(key, desc, data, is_animated) => {
                        if let Some((_, old_data)) = state.pending.remove(&(painter_id, key)) {
                            dropped_payloads.push(old_data);
                        }
                        *state.pending_ordered.entry((painter_id, key)).or_insert(0) += 1;
                        passthrough.push(ImageUpdate::AddImage(key, desc, data, is_animated));
                    },
                    ImageUpdate::DeleteImage(key) => {
                        if let Some((_, old_data)) = state.pending.remove(&(painter_id, key)) {
                            self.replaced_updates.fetch_add(1, Ordering::Relaxed);
                            dropped_payloads.push(old_data);
                        }
                        passthrough.push(ImageUpdate::DeleteImage(key));
                    },
                    ImageUpdate::UpdateImage(key, desc, data, Some(epoch)) => {
                        if let Some((_, old_data)) = state.pending.remove(&(painter_id, key)) {
                            dropped_payloads.push(old_data);
                        }
                        *state.pending_ordered.entry((painter_id, key)).or_insert(0) += 1;
                        passthrough.push(ImageUpdate::UpdateImage(key, desc, data, Some(epoch)));
                    },
                    ImageUpdate::UpdateAnimatedImage(key, desc, data) => {
                        if let Some((_, old_data)) = state.pending.remove(&(painter_id, key)) {
                            dropped_payloads.push(old_data);
                        }
                        *state.pending_ordered.entry((painter_id, key)).or_insert(0) += 1;
                        passthrough.push(ImageUpdate::UpdateAnimatedImage(key, desc, data));
                    },
                    ImageUpdate::UpdateImageForAnimation(key, desc) => {
                        if let Some((_, old_data)) = state.pending.remove(&(painter_id, key)) {
                            dropped_payloads.push(old_data);
                        }
                        *state.pending_ordered.entry((painter_id, key)).or_insert(0) += 1;
                        passthrough.push(ImageUpdate::UpdateImageForAnimation(key, desc));
                    },
                    ImageUpdate::ExternalImageUpdated(key) => {
                        passthrough.push(ImageUpdate::ExternalImageUpdated(key));
                    },
                }
            }
            need_wakeup = staged_any && state.wakeup_pending.insert(painter_id);
        }

        // Drop replaced payloads outside the lock so deallocation never blocks producers/consumers.
        drop(dropped_payloads);
        (passthrough, need_wakeup)
    }

    /// Record that `Painter` has processed one ordered update (`AddImage`,
    /// epoch-bearing `UpdateImage`, or `UpdateImageForAnimation`) for `key`.
    /// Returns `true` if all in-flight ordered updates for `key` have drained
    /// and a staged coalesced update is now ready to flush.
    pub fn mark_ordered_update_applied(&self, painter_id: PainterId, key: ImageKey) -> bool {
        let mut state = self.state.lock().expect("poisoned");
        let drained_ordered = match state.pending_ordered.get_mut(&(painter_id, key)) {
            Some(count) if *count > 1 => {
                *count -= 1;
                false
            },
            Some(_) => {
                state.pending_ordered.remove(&(painter_id, key));
                true
            },
            None => true,
        };
        drained_ordered && state.pending.contains_key(&(painter_id, key))
    }

    /// Record that `Painter` has processed `DeleteImage(key)`, dropping any
    /// staged update that may have arrived concurrently.
    pub fn mark_image_deleted(&self, painter_id: PainterId, key: ImageKey) {
        let dropped = {
            let mut state = self.state.lock().expect("poisoned");
            state.pending_ordered.remove(&(painter_id, key));
            state.pending.remove(&(painter_id, key))
        };
        drop(dropped);
    }

    /// Clear the pending wakeup flag for `painter_id` when `Paint` receives
    /// `PaintMessage::FlushCoalescedImageUpdates`.
    pub fn clear_wakeup(&self, painter_id: PainterId) {
        let mut state = self.state.lock().expect("poisoned");
        state.wakeup_pending.remove(&painter_id);
    }

    /// Atomically drain all ready coalesced updates for `painter_id` (skipping
    /// any key with an in-flight ordered update still in the FIFO channel).
    pub fn drain_ready(
        &self,
        painter_id: PainterId,
    ) -> Vec<(ImageKey, ImageDescriptor, SerializableImageData)> {
        let mut state = self.state.lock().expect("poisoned");
        let ready_keys: Vec<ImageKey> = state
            .pending
            .keys()
            .filter(|&&(pid, key)| {
                pid == painter_id && !state.pending_ordered.contains_key(&(pid, key))
            })
            .map(|&(_, key)| key)
            .collect();
        if ready_keys.is_empty() {
            return Vec::new();
        }
        state.wakeup_pending.remove(&painter_id);
        let mut drained = Vec::with_capacity(ready_keys.len());
        for key in ready_keys {
            if let Some((desc, data)) = state.pending.remove(&(painter_id, key)) {
                drained.push((key, desc, data));
            }
        }
        self.flushed_updates
            .fetch_add(drained.len() as u64, Ordering::Relaxed);
        drained
    }

    pub fn stats(&self) -> CoalescingImageUpdateStats {
        let pending_keys = self.state.lock().expect("poisoned").pending.len();
        CoalescingImageUpdateStats {
            enqueued: self.enqueued_updates.load(Ordering::Relaxed),
            replaced: self.replaced_updates.load(Ordering::Relaxed),
            flushed: self.flushed_updates.load(Ordering::Relaxed),
            pending_keys,
        }
    }
}

/// Sends messages to `Paint`.
#[derive(Clone)]
pub struct PaintProxy {
    pub sender: Sender<Result<PaintMessage, SendError>>,
    /// Access to [`Self::sender`] that is possible to send across an IPC
    /// channel. These messages are routed via the router thread to
    /// [`Self::sender`].
    pub cross_process_paint_api: CrossProcessPaintApi,
    pub event_loop_waker: Box<dyn EventLoopWaker>,
    /// Shared per-image-key coalescing queue for epoch-less `UpdateImage` payloads.
    pub coalesced_image_updates: Arc<CoalescingImageUpdateQueue>,
}

impl OpaqueSender<PaintMessage> for PaintProxy {
    fn send(&self, message: PaintMessage) {
        PaintProxy::send(self, message)
    }
}

impl PaintProxy {
    pub fn send(&self, msg: PaintMessage) {
        self.route_msg(Ok(msg))
    }

    /// Helper method to route a deserialized IPC message to the receiver.
    ///
    /// This method is a temporary solution, and will be removed when migrating
    /// to `GenericChannel`.
    pub fn route_msg(&self, msg: Result<PaintMessage, SendError>) {
        match msg {
            Ok(PaintMessage::UpdateImages(painter_id, updates)) => {
                let (passthrough, need_wakeup) = self
                    .coalesced_image_updates
                    .intercept_updates(painter_id, updates);
                let mut woke = false;
                if !passthrough.is_empty() {
                    if let Err(err) = self
                        .sender
                        .send(Ok(PaintMessage::UpdateImages(painter_id, passthrough)))
                    {
                        warn!("Failed to send response ({:?}).", err);
                    }
                    woke = true;
                }
                if need_wakeup {
                    if let Err(err) = self
                        .sender
                        .send(Ok(PaintMessage::FlushCoalescedImageUpdates(painter_id)))
                    {
                        warn!("Failed to send response ({:?}).", err);
                    }
                    woke = true;
                }
                if woke {
                    self.event_loop_waker.wake();
                }
            },
            other => {
                if let Err(err) = self.sender.send(other) {
                    warn!("Failed to send response ({:?}).", err);
                }
                self.event_loop_waker.wake();
            },
        }
    }
}

/// Messages from (or via) the constellation thread to `Paint`.
#[derive(Deserialize, IntoStaticStr, Serialize)]
pub enum PaintMessage {
    /// Alerts `Paint` that the given pipeline has changed whether it is running animations.
    ChangeRunningAnimationsState(WebViewId, PipelineId, AnimationState),
    /// Updates the frame tree for the given webview.
    SetFrameTreeForWebView(WebViewId, SendableFrameTree),
    /// Set whether to use less resources by stopping animations.
    SetThrottled(WebViewId, PipelineId, bool),
    /// WebRender has produced a new frame. This message informs `Paint` that
    /// the frame is ready. It contains a bool to indicate if it needs to composite, the
    /// `DocumentId` of the new frame and the `PainterId` of the associated painter.
    NewWebRenderFrameReady(PainterId, DocumentId, bool),
    /// The paint thread has finished rasterizing a frame into its swap chain.
    /// The frame still needs to be consumed (imported and blitted) on the
    /// compositor thread, which requires a repaint.
    PaintThreadFrameReady(PainterId),
    /// Script or the Constellation is notifying the renderer that a Pipeline has finished
    /// shutting down. The renderer will not discard the Pipeline until both report that
    /// they have fully shut it down, to avoid recreating it due to any subsequent
    /// messages.
    PipelineExited(WebViewId, PipelineId, PipelineExitSource),
    /// Embedder-signalled memory pressure: flush everything WebRender can drop
    /// (render-target pool, cached glyphs/images) — the last hop of the
    /// constellation's NotifyMemoryPressure handling.
    MemoryPressure,
    /// Inform WebRender of the existence of this pipeline.
    SendInitialTransaction(WebViewId, WebRenderPipelineId),
    /// Scroll the given node ([`ExternalScrollId`]) by the provided delta. This
    /// will only adjust the node's scroll position and will *not* do panning in
    /// the pinch zoom viewport.
    ScrollNodeByDelta(
        WebViewId,
        WebRenderPipelineId,
        LayoutVector2D,
        ExternalScrollId,
    ),
    /// Scroll the WebView's viewport by the given delta. This will also do panning
    /// in the pinch zoom viewport if possible and the remaining delta will be used
    /// to scroll the root layer.
    ScrollViewportByDelta(WebViewId, LayoutVector2D),
    /// Update the rendering epoch of the given `Pipeline`.
    UpdateEpoch {
        /// The [`WebViewId`] that this display list belongs to.
        webview_id: WebViewId,
        /// The [`PipelineId`] of the `Pipeline` to update.
        pipeline_id: PipelineId,
        /// The new [`Epoch`] value.
        epoch: Epoch,
    },
    /// Update non-passive `wheel` event listener state for a pipeline so `Paint` can
    /// decide whether compositor wheel scrolling can fast-path without waiting for script.
    SetWheelListenerState {
        /// The [`WebViewId`] that this pipeline belongs to.
        webview_id: WebViewId,
        /// The [`PipelineId`] of the `Pipeline` to update.
        pipeline_id: PipelineId,
        /// Whether `Window`, `Document`, `documentElement`, or `body` has a non-passive `wheel` listener.
        has_document_non_passive_wheel: bool,
        /// Monotonic generation of element-level non-passive `wheel` listener state.
        generation: u64,
    },
    /// Inform WebRender of a new display list for the given pipeline.
    SendDisplayList {
        /// The [`WebViewId`] that this display list belongs to.
        webview_id: WebViewId,
        /// A descriptor of this display list used to construct this display list from raw data.
        display_list_descriptor: BuiltDisplayListDescriptor,
        /// A [`GenericReceiver`] used to send the [`PaintDisplayListInfo`].
        display_list_info_receiver: GenericReceiver<PaintDisplayListInfo>,
        /// A [`GenericReceiver`] used to send the serialized  version of `DisplayListPayload.
        display_list_data_receiver: GenericReceiver<SerializableDisplayListPayload>,
    },
    /// Ask the renderer to generate a frame for the current set of display lists
    /// from the given `PainterId`s that have been sent to the renderer.
    GenerateFrame(Vec<PainterId>),
    /// Create a new image key. The result will be returned via the
    /// provided channel sender.
    GenerateImageKey(WebViewId, GenericSender<ImageKey>),
    /// The same as the above but it will be forwarded to the pipeline instead
    /// of send via a channel.
    GenerateImageKeysForPipeline(WebViewId, PipelineId),
    /// Update a script-sampled transform animation dynamic property. This avoids
    /// rebuilding layout and display lists for narrow transform-only animations.
    UpdateTransformAnimation {
        webview_id: WebViewId,
        pipeline_id: PipelineId,
        key: PropertyBindingKey<LayoutTransform>,
        transform: LayoutTransform,
    },
    /// Perform a resource update operation.
    UpdateImages(PainterId, SmallVec<[ImageUpdate; 1]>),
    /// Wakeup signal indicating one or more epoch-less image updates are staged
    /// in [`CoalescingImageUpdateQueue`] for the given [`PainterId`].
    FlushCoalescedImageUpdates(PainterId),
    /// Wakeup signal indicating that display lists deferred by the churn
    /// rate-limiter are ready to be forwarded to WebRender for the given
    /// [`WebViewId`]. Sent from a one-shot timer thread spawned when the first
    /// deferral happens; this is what guarantees that the *last* display list
    /// of a burst always lands even when the page goes completely quiet.
    FlushDeferredDisplayLists(WebViewId),
    /// Pause all pipeline display list processing for the given pipeline until the
    /// following image updates have been received. This is used to ensure that canvas
    /// elements have had a chance to update their rendering and send the image update to
    /// the renderer before their associated display list is actually displayed.
    DelayNewFrameForCanvas(WebViewId, PipelineId, Epoch, Vec<ImageKey>),

    /// Generate a new batch of font keys which can be used to allocate
    /// keys asynchronously.
    GenerateFontKeys(
        usize,
        usize,
        GenericSender<(Vec<FontKey>, Vec<FontInstanceKey>)>,
        PainterId,
    ),
    /// Add a font with the given data and font key.
    AddFont(PainterId, FontKey, Arc<GenericSharedMemory>, u32),
    /// Add a system font with the given font key and handle.
    AddSystemFont(PainterId, FontKey, NativeFontHandle),
    /// Add an instance of a font with the given instance key.
    AddFontInstance(
        PainterId,
        FontInstanceKey,
        FontKey,
        f32,
        FontInstanceFlags,
        FontInstancePlatformOptions,
        Vec<FontVariation>,
    ),
    /// Remove the given font resources from our WebRender instance.
    RemoveFonts(PainterId, Vec<FontKey>, Vec<FontInstanceKey>),
    /// Measure the current memory usage associated with `Paint`.
    /// The report must be sent on the provided channel once it's complete.
    CollectMemoryReport(ReportsChan),
    /// A top-level frame has parsed a viewport metatag and is sending the new constraints.
    Viewport(WebViewId, ViewportDescription),
    /// Let `Paint` know that the given WebView is ready to have a screenshot taken
    /// after the given pipeline's epochs have been rendered.
    ScreenshotReadinessReponse(
        WebViewId,
        FxHashMap<PipelineId, Epoch>,
        embedder_traits::ScreenshotReadiness,
    ),
}

impl Debug for PaintMessage {
    fn fmt(&self, formatter: &mut Formatter) -> Result<(), Error> {
        let string: &'static str = self.into();
        write!(formatter, "{string}")
    }
}

#[derive(Deserialize, Serialize)]
pub struct SendableFrameTree {
    pub pipeline: CompositionPipeline,
    pub children: Vec<SendableFrameTree>,
}

/// The subset of the pipeline that is needed for layer composition.
#[derive(Clone, Deserialize, Serialize)]
pub struct CompositionPipeline {
    pub id: PipelineId,
    pub webview_id: WebViewId,
}

/// A polygon clip mask owned exclusively by one display list.
/// Pixel data is uploaded only when Paint submits that list to WebRender.
#[derive(Serialize, Deserialize)]
pub struct DisplayListClipMask {
    pub key: ImageKey,
    pub descriptor: ImageDescriptor,
    pub pixels: GenericSharedMemory,
}

/// A serializable version of `DisplayListPayload`.
#[derive(Serialize, Deserialize)]
pub struct SerializableDisplayListPayload {
    /// Serde encoded bytes of the display list' `DisplayItems` and their supporting data.
    #[serde(with = "serde_bytes")]
    pub items_data: Vec<u8>,

    #[serde(with = "serde_bytes")]
    pub spatial_tree: Vec<u8>,

    pub clip_masks: Vec<DisplayListClipMask>,
}

/// A mechanism to send messages from ScriptThread to the parent process' WebRender instance.
#[derive(Clone, Deserialize, MallocSizeOf, Serialize)]
pub struct CrossProcessPaintApi(GenericCallback<PaintMessage>);

impl CrossProcessPaintApi {
    /// Create a new [`CrossProcessPaintApi`] struct.
    pub fn new(callback: GenericCallback<PaintMessage>) -> Self {
        CrossProcessPaintApi(callback)
    }

    /// Create a new [`CrossProcessPaintApi`] struct that does not have a listener on the other
    /// end to use for unit testing.
    pub fn dummy() -> Self {
        Self::dummy_with_callback(None)
    }

    /// Create a new [`CrossProcessPaintApi`] struct for unit testing with an optional callback
    /// that can respond to `PaintMessage`s.
    pub fn dummy_with_callback(
        callback: Option<Box<dyn Fn(PaintMessage) + Send + 'static>>,
    ) -> Self {
        let callback = GenericCallback::new(move |msg| {
            if let Some(ref handler) = callback &&
                let Ok(paint_message) = msg
            {
                handler(paint_message);
            }
        })
        .unwrap();
        Self(callback)
    }

    /// Inform WebRender of the existence of this pipeline.
    pub fn send_initial_transaction(&self, webview_id: WebViewId, pipeline: WebRenderPipelineId) {
        if let Err(e) = self
            .0
            .send(PaintMessage::SendInitialTransaction(webview_id, pipeline))
        {
            warn!("Error sending initial transaction: {}", e);
        }
    }

    /// Scroll the given node ([`ExternalScrollId`]) by the provided delta. This
    /// will only adjust the node's scroll position and will *not* do panning in
    /// the pinch zoom viewport.
    pub fn scroll_node_by_delta(
        &self,
        webview_id: WebViewId,
        pipeline_id: WebRenderPipelineId,
        delta: LayoutVector2D,
        scroll_id: ExternalScrollId,
    ) {
        if let Err(error) = self.0.send(PaintMessage::ScrollNodeByDelta(
            webview_id,
            pipeline_id,
            delta,
            scroll_id,
        )) {
            warn!("Error scrolling node: {error}");
        }
    }

    /// Scroll the WebView's viewport by the given delta. This will also do panning
    /// in the pinch zoom viewport if possible and the remaining delta will be used
    /// to scroll the root layer.
    ///
    /// Note the value provided here is in `DeviceIndependentPixels` and will first be
    /// converted to `DevicePixels` by the renderer.
    pub fn scroll_viewport_by_delta(&self, webview_id: WebViewId, delta: LayoutVector2D) {
        if let Err(error) = self
            .0
            .send(PaintMessage::ScrollViewportByDelta(webview_id, delta))
        {
            warn!("Error scroll viewport: {error}");
        }
    }

    pub fn delay_new_frame_for_canvas(
        &self,
        webview_id: WebViewId,
        pipeline_id: PipelineId,
        canvas_epoch: Epoch,
        image_keys: Vec<ImageKey>,
    ) {
        if let Err(error) = self.0.send(PaintMessage::DelayNewFrameForCanvas(
            webview_id,
            pipeline_id,
            canvas_epoch,
            image_keys,
        )) {
            warn!("Error delaying frames for canvas image updates {error:?}");
        }
    }

    pub fn update_transform_animation(
        &self,
        webview_id: WebViewId,
        pipeline_id: PipelineId,
        key: PropertyBindingKey<LayoutTransform>,
        transform: LayoutTransform,
    ) {
        if let Err(error) = self.0.send(PaintMessage::UpdateTransformAnimation {
            webview_id,
            pipeline_id,
            key,
            transform,
        }) {
            warn!("Error updating transform animation for pipeline: {error:?}");
        }
    }

    /// Inform the renderer that the rendering epoch has advanced. This typically happens after
    /// a new display list is sent and/or canvas and animated images are updated.
    pub fn update_epoch(&self, webview_id: WebViewId, pipeline_id: PipelineId, epoch: Epoch) {
        if let Err(error) = self.0.send(PaintMessage::UpdateEpoch {
            webview_id,
            pipeline_id,
            epoch,
        }) {
            warn!("Error updating epoch for pipeline: {error:?}");
        }
    }

    /// Inform the renderer about non-passive `wheel` listener state for a pipeline.
    pub fn set_wheel_listener_state(
        &self,
        webview_id: WebViewId,
        pipeline_id: PipelineId,
        has_document_non_passive_wheel: bool,
        generation: u64,
    ) {
        if let Err(error) = self.0.send(PaintMessage::SetWheelListenerState {
            webview_id,
            pipeline_id,
            has_document_non_passive_wheel,
            generation,
        }) {
            warn!("Error updating wheel listener state for pipeline: {error:?}");
        }
    }

    /// Inform WebRender of a new display list for the given pipeline.
    /// We send the `PaintDisplayListInfo` and `DisplayListPayload` separately to not overwhelm
    /// the ipc_channel (see <https://github.com/servo/servo/pull/36484>)
    #[servo_tracing::instrument(skip_all)]
    pub fn send_display_list(
        &self,
        webview_id: WebViewId,
        display_list_info: &PaintDisplayListInfo,
        list: BuiltDisplayList,
    ) {
        self.send_display_list_with_clip_masks(webview_id, display_list_info, list, Vec::new());
    }

    /// Send a display list and its exclusive clip-mask allocations together.
    #[servo_tracing::instrument(skip_all)]
    pub fn send_display_list_with_clip_masks(
        &self,
        webview_id: WebViewId,
        display_list_info: &PaintDisplayListInfo,
        list: BuiltDisplayList,
        clip_masks: Vec<DisplayListClipMask>,
    ) {
        let (display_list_data, display_list_descriptor) = list.into_data();

        // Identity dedup: heavy-site JS continuously invalidates rendering without
        // producing visual change (layout probes, observer churn), which rebuilds
        // byte-identical display lists at frame rate. Retransmitting and
        // re-rasterizing those costs the entire render pipeline for zero visual
        // delta — on software rasterization it is the dominant idle cost of the
        // browser. Hash the serialized content bytes and skip the retransmission
        // when identical to what this pipeline already sent. Scroll position is
        // not part of the content bytes (it lives in external scroll state), so
        // scrolling is unaffected. `PaintDisplayListInfo` (epoch, timings) only
        // matters when content actually changes.
        let content_hash = fnv1a64(&display_list_data.items_data) ^
            fnv1a64(&display_list_data.spatial_tree).rotate_left(32);
        {
            static LAST_HASHES: std::sync::Mutex<Option<std::collections::HashMap<(WebViewId, WebRenderPipelineId), u64>>> =
                std::sync::Mutex::new(None);
            let mut guard = LAST_HASHES.lock().unwrap();
            let map = guard.get_or_insert_with(Default::default);
            let key = (webview_id, display_list_info.pipeline_id);
            if map.get(&key) == Some(&content_hash) {
                // The retransmission is skipped, but the epoch still has to
                // reach the painter in order: screenshot readiness tracks
                // display list arrival, and a skipped list never arrives.
                // Publishing here keeps the ordering guarantee — this is the
                // same sender the list would have travelled on.
                self.update_epoch(
                    webview_id,
                    display_list_info.pipeline_id.into(),
                    display_list_info.epoch,
                );
                if std::env::var("FEATHER_RENDER_DEBUG").is_ok() {
                    use std::sync::atomic::{AtomicU64, Ordering};
                    static SKIPS: AtomicU64 = AtomicU64::new(0);
                    let n = SKIPS.fetch_add(1, Ordering::Relaxed) + 1;
                    if n % 100 == 1 {
                        eprintln!("[dldedup] skipped identical display list x{n}");
                    }
                }
                return;
            }
            map.insert(key, content_hash);
        }

        let (display_list_data_sender, display_list_data_receiver) =
            generic_channel::channel().unwrap();
        let (display_list_info_sender, display_list_info_receiver) =
            generic_channel::channel().unwrap();
        if let Err(e) = self.0.send(PaintMessage::SendDisplayList {
            webview_id,
            display_list_descriptor,
            display_list_info_receiver,
            display_list_data_receiver,
        }) {
            warn!("Error sending display list: {}", e);
        }

        if let Err(error) = display_list_info_sender.send(display_list_info.clone()) {
            warn!("Error sending display list info: {error}. Not sending the rest");
            return;
        }
        let display_list_data = SerializableDisplayListPayload {
            items_data: display_list_data.items_data,
            spatial_tree: display_list_data.spatial_tree,
            clip_masks,
        };

        if let Err(error) = display_list_data_sender.send(display_list_data) {
            warn!("Error sending display list: {error}");
        }
    }

    /// Ask the Servo renderer to generate a new frame after having new display lists.
    pub fn generate_frame(&self, painter_ids: Vec<PainterId>) {
        if let Err(error) = self.0.send(PaintMessage::GenerateFrame(painter_ids)) {
            warn!("Error generating frame: {error}");
        }
    }

    /// Create a new image key. Blocks until the key is available.
    pub fn generate_image_key_blocking(&self, webview_id: WebViewId) -> Option<ImageKey> {
        let (sender, receiver) = generic_channel::channel().unwrap();
        self.0
            .send(PaintMessage::GenerateImageKey(webview_id, sender))
            .ok()?;
        receiver.recv().ok()
    }

    /// Sends a message to `Paint` for creating new image keys.
    /// `Paint` will then send a batch of keys over the constellation to the script_thread
    /// and the appropriate pipeline.
    pub fn generate_image_key_async(&self, webview_id: WebViewId, pipeline_id: PipelineId) {
        if let Err(e) = self.0.send(PaintMessage::GenerateImageKeysForPipeline(
            webview_id,
            pipeline_id,
        )) {
            warn!("Could not send image keys to Paint {}", e);
        }
    }

    pub fn add_image(
        &self,
        key: ImageKey,
        descriptor: ImageDescriptor,
        data: SerializableImageData,
        is_animated_image: bool,
    ) {
        self.update_images(
            key.into(),
            [ImageUpdate::AddImage(
                key,
                descriptor,
                data,
                is_animated_image,
            )]
            .into(),
        );
    }

    pub fn update_image(
        &self,
        key: ImageKey,
        descriptor: ImageDescriptor,
        data: SerializableImageData,
        epoch: Option<Epoch>,
    ) {
        self.update_images(
            key.into(),
            [ImageUpdate::UpdateImage(key, descriptor, data, epoch)].into(),
        );
    }

    pub fn delete_image(&self, key: ImageKey) {
        self.update_images(key.into(), [ImageUpdate::DeleteImage(key)].into());
    }

    /// Perform an image resource update operation.
    pub fn update_images(&self, painter_id: PainterId, updates: SmallVec<[ImageUpdate; 1]>) {
        if let Err(e) = self.0.send(PaintMessage::UpdateImages(painter_id, updates)) {
            warn!("error sending image updates: {}", e);
        }
    }

    pub fn remove_unused_font_resources(
        &self,
        painter_id: PainterId,
        keys: Vec<FontKey>,
        instance_keys: Vec<FontInstanceKey>,
    ) {
        if keys.is_empty() && instance_keys.is_empty() {
            return;
        }
        let _ = self
            .0
            .send(PaintMessage::RemoveFonts(painter_id, keys, instance_keys));
    }

    pub fn add_font_instance(
        &self,
        font_instance_key: FontInstanceKey,
        font_key: FontKey,
        size: f32,
        flags: FontInstanceFlags,
        options: FontInstancePlatformOptions,
        variations: Vec<FontVariation>,
    ) {
        let _x = self.0.send(PaintMessage::AddFontInstance(
            font_key.into(),
            font_instance_key,
            font_key,
            size,
            flags,
            options,
            variations,
        ));
    }

    pub fn add_font(&self, font_key: FontKey, data: Arc<GenericSharedMemory>, index: u32) {
        let _ = self.0.send(PaintMessage::AddFont(
            font_key.into(),
            font_key,
            data,
            index,
        ));
    }

    pub fn add_system_font(&self, font_key: FontKey, handle: NativeFontHandle) {
        let _ = self.0.send(PaintMessage::AddSystemFont(
            font_key.into(),
            font_key,
            handle,
        ));
    }

    pub fn fetch_font_keys(
        &self,
        number_of_font_keys: usize,
        number_of_font_instance_keys: usize,
        painter_id: PainterId,
    ) -> (Vec<FontKey>, Vec<FontInstanceKey>) {
        let (sender, receiver) = generic_channel::channel().expect("Could not create IPC channel");
        let _ = self.0.send(PaintMessage::GenerateFontKeys(
            number_of_font_keys,
            number_of_font_instance_keys,
            sender,
            painter_id,
        ));
        receiver.recv().unwrap()
    }

    pub fn viewport(&self, webview_id: WebViewId, description: ViewportDescription) {
        let _ = self.0.send(PaintMessage::Viewport(webview_id, description));
    }

    pub fn pipeline_exited(
        &self,
        webview_id: WebViewId,
        pipeline_id: PipelineId,
        source: PipelineExitSource,
    ) {
        let _ = self.0.send(PaintMessage::PipelineExited(
            webview_id,
            pipeline_id,
            source,
        ));
    }
}

#[derive(Clone)]
pub struct PainterSurfmanDetails {
    pub connection: Connection,
    pub adapter: Adapter,
    /// True when the painter composites content in software (swgl) — WebGL
    /// output then cannot be texture-shared and must reach WebRender through
    /// the readback composite path. The connection above is still a real
    /// hardware-GL connection (created independently of the painter), it is
    /// only the compositing side that is software.
    pub software_composite: bool,
}

#[derive(Clone, Default)]
pub struct PainterSurfmanDetailsMap(Arc<Mutex<HashMap<PainterId, PainterSurfmanDetails>>>);

impl PainterSurfmanDetailsMap {
    pub fn get(&self, painter_id: PainterId) -> Option<PainterSurfmanDetails> {
        let map = self.0.lock().expect("poisoned");
        map.get(&painter_id).cloned()
    }

    pub fn insert(&self, painter_id: PainterId, details: PainterSurfmanDetails) {
        let mut map = self.0.lock().expect("poisoned");
        let existing = map.insert(painter_id, details);
        assert!(existing.is_none())
    }

    pub fn remove(&self, painter_id: PainterId) {
        let mut map = self.0.lock().expect("poisoned");
        map.remove(&painter_id);
    }
}

/// This trait is used as a bridge between the different GL clients
/// in Servo that handles WebRender ExternalImages and the WebRender
/// ExternalImageHandler API.
//
/// This trait is used to notify lock/unlock messages and get the
/// required info that WR needs.
pub trait WebRenderExternalImageApi {
    fn lock(&mut self, id: u64) -> (ExternalImageSource<'_>, UntypedSize2D<i32>);
    fn unlock(&mut self, id: u64);
}

/// Type of WebRender External Image Handler.
#[derive(Clone, Copy)]
pub enum WebRenderImageHandlerType {
    WebGl,
    Media,
    WebGpu,
}

/// List of WebRender external images to be shared among all external image
/// consumers (WebGL, Media, WebGPU).
/// It ensures that external image identifiers are unique.
#[derive(Default)]
struct WebRenderExternalImageIdManagerInner {
    /// Map of all generated external images.
    external_images: FxHashMap<ExternalImageId, WebRenderImageHandlerType>,
    /// Id generator for the next external image identifier.
    next_image_id: u64,
}

#[derive(Default, Clone)]
pub struct WebRenderExternalImageIdManager(Arc<RwLock<WebRenderExternalImageIdManagerInner>>);

impl WebRenderExternalImageIdManager {
    pub fn next_id(&mut self, handler_type: WebRenderImageHandlerType) -> ExternalImageId {
        let mut inner = self.0.write();
        inner.next_image_id += 1;
        let key = ExternalImageId(inner.next_image_id);
        inner.external_images.insert(key, handler_type);
        key
    }

    pub fn remove(&mut self, key: &ExternalImageId) {
        self.0.write().external_images.remove(key);
    }

    pub fn get(&self, key: &ExternalImageId) -> Option<WebRenderImageHandlerType> {
        self.0.read().external_images.get(key).cloned()
    }
}

/// WebRender External Image Handler implementation.
pub struct WebRenderExternalImageHandlers {
    /// WebGL handler.
    webgl_handler: Option<Box<dyn WebRenderExternalImageApi>>,
    /// Media player handler.
    media_handler: Option<Box<dyn WebRenderExternalImageApi>>,
    /// WebGPU handler.
    webgpu_handler: Option<Box<dyn WebRenderExternalImageApi>>,
    /// A [`WebRenderExternalImageIdManager`] responsible for creating new [`ExternalImageId`]s.
    /// This is shared with the WebGL, WebGPU, and hardware-accelerated media threads and
    /// all other instances of [`WebRenderExternalImageHandlers`] -- one per WebRender instance.
    id_manager: WebRenderExternalImageIdManager,
}

impl WebRenderExternalImageHandlers {
    pub fn new(id_manager: WebRenderExternalImageIdManager) -> Self {
        Self {
            webgl_handler: Default::default(),
            media_handler: Default::default(),
            webgpu_handler: Default::default(),
            id_manager,
        }
    }

    pub fn id_manager(&self) -> WebRenderExternalImageIdManager {
        self.id_manager.clone()
    }

    pub fn set_handler(
        &mut self,
        handler: Box<dyn WebRenderExternalImageApi>,
        handler_type: WebRenderImageHandlerType,
    ) {
        match handler_type {
            WebRenderImageHandlerType::WebGl => self.webgl_handler = Some(handler),
            WebRenderImageHandlerType::Media => self.media_handler = Some(handler),
            WebRenderImageHandlerType::WebGpu => self.webgpu_handler = Some(handler),
        }
    }
}

impl ExternalImageHandler for WebRenderExternalImageHandlers {
    /// Lock the external image. Then, WR could start to read the
    /// image content.
    /// The WR client should not change the image content until the
    /// unlock() call.
    fn lock(
        &mut self,
        key: ExternalImageId,
        _channel_index: u8,
        _is_composited: bool,
    ) -> ExternalImage<'_> {
        let handler_type = self
            .id_manager()
            .get(&key)
            .expect("Tried to get unknown external image");
        match handler_type {
            WebRenderImageHandlerType::WebGl => {
                let (source, size) = self.webgl_handler.as_mut().unwrap().lock(key.0);
                match source {
                    ExternalImageSource::NativeTexture(texture_id) => ExternalImage {
                        uv: TexelRect::new(0.0, size.height as f32, size.width as f32, 0.0),
                        source: ExternalImageSource::NativeTexture(texture_id),
                    },
                    // Software-composited frames are read back into memory and
                    // already flipped into top-down row order — pass through
                    // with an unflipped texel rect.
                    ExternalImageSource::RawData(_) => ExternalImage {
                        uv: TexelRect::new(0.0, 0.0, size.width as f32, size.height as f32),
                        source,
                    },
                    other => ExternalImage {
                        uv: TexelRect::new(0.0, 0.0, size.width as f32, size.height as f32),
                        source: other,
                    },
                }
            },
            WebRenderImageHandlerType::Media => {
                let (source, size) = self.media_handler.as_mut().unwrap().lock(key.0);
                let texture_id = match source {
                    ExternalImageSource::NativeTexture(b) => b,
                    _ => panic!("Wrong type"),
                };
                // GStreamer's Linux GL textures already use WebRender's
                // top-down texel orientation. macOS conversion output is
                // flipped in its own shader to match the historical inverted
                // media TexelRect below.
                let uv = if cfg!(target_os = "linux") {
                    TexelRect::new(0.0, 0.0, size.width as f32, size.height as f32)
                } else {
                    TexelRect::new(0.0, size.height as f32, size.width as f32, 0.0)
                };
                ExternalImage {
                    uv,
                    source: ExternalImageSource::NativeTexture(texture_id),
                }
            },
            WebRenderImageHandlerType::WebGpu => {
                let (source, size) = self.webgpu_handler.as_mut().unwrap().lock(key.0);
                ExternalImage {
                    uv: TexelRect::new(0.0, size.height as f32, size.width as f32, 0.0),
                    source,
                }
            },
        }
    }

    /// Unlock the external image. The WR should not read the image
    /// content after this call.
    fn unlock(&mut self, key: ExternalImageId, _channel_index: u8) {
        let handler_type = self
            .id_manager()
            .get(&key)
            .expect("Tried to get unknown external image");
        match handler_type {
            WebRenderImageHandlerType::WebGl => self.webgl_handler.as_mut().unwrap().unlock(key.0),
            WebRenderImageHandlerType::Media => self.media_handler.as_mut().unwrap().unlock(key.0),
            WebRenderImageHandlerType::WebGpu => {
                self.webgpu_handler.as_mut().unwrap().unlock(key.0)
            },
        };
    }
}

#[derive(Deserialize, Serialize)]
/// Serializable image updates that must be performed by WebRender.
pub enum ImageUpdate {
    /// Register a new image.
    AddImage(
        ImageKey,
        ImageDescriptor,
        SerializableImageData,
        bool, /* is_animated_image */
    ),
    /// Delete a previously registered image registration.
    DeleteImage(ImageKey),
    /// Update an existing image registration.
    UpdateImage(
        ImageKey,
        ImageDescriptor,
        SerializableImageData,
        Option<Epoch>,
    ),
    /// Replace the bounded pixel window for an animated image. This is ordered
    /// like a structural update rather than coalesced like an epoch-less video
    /// frame update.
    UpdateAnimatedImage(ImageKey, ImageDescriptor, SerializableImageData),
    /// Update an [`ImageDescriptor`] for an existing image. This is used primarily
    /// to modify the data offset for image animations.
    UpdateImageForAnimation(ImageKey, ImageDescriptor),
    /// Notify that the contents of an external image changed in place. External
    /// video textures keep the same image key and texture handle, so there is no
    /// WebRender resource update to perform; this invalidation exists solely to
    /// generate the frame that samples the changed texture.
    ExternalImageUpdated(ImageKey),
}

impl Debug for ImageUpdate {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AddImage(image_key, image_desc, _, is_animated_image) => f
                .debug_tuple("AddImage")
                .field(image_key)
                .field(image_desc)
                .field(is_animated_image)
                .finish(),
            Self::DeleteImage(image_key) => f.debug_tuple("DeleteImage").field(image_key).finish(),
            Self::UpdateImage(image_key, image_desc, _, epoch) => f
                .debug_tuple("UpdateImage")
                .field(image_key)
                .field(image_desc)
                .field(epoch)
                .finish(),
            Self::UpdateAnimatedImage(image_key, image_desc, _) => f
                .debug_tuple("UpdateAnimatedImage")
                .field(image_key)
                .field(image_desc)
                .finish(),
            Self::UpdateImageForAnimation(image_key, image_desc) => f
                .debug_tuple("UpdateAnimation")
                .field(image_key)
                .field(image_desc)
                .finish(),
            Self::ExternalImageUpdated(image_key) => f
                .debug_tuple("ExternalImageUpdated")
                .field(image_key)
                .finish(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
/// Serialized `ImageData`.
pub enum SerializableImageData {
    /// A simple series of bytes, provided by the embedding and owned by WebRender.
    /// The format is stored out-of-band, currently in ImageDescriptor.
    Raw(GenericSharedMemory),
    /// An image owned by the embedding, and referenced by WebRender. This may
    /// take the form of a texture or a heap-allocated buffer.
    External(ExternalImageData),
}

impl From<SerializableImageData> for ImageData {
    fn from(value: SerializableImageData) -> Self {
        match value {
            SerializableImageData::Raw(shared_memory) => {
                ImageData::Raw(shared_memory.into_arc_vec())
            },
            SerializableImageData::External(image) => ImageData::External(image),
        }
    }
}

/// A trait that exposes the embedding layer's `WebView` to the Servo renderer.
/// This is to prevent a dependency cycle between the renderer and the embedding
/// layer.
pub trait WebViewTrait {
    fn id(&self) -> WebViewId;
    fn screen_geometry(&self) -> Option<ScreenGeometry>;
    fn set_animating(&self, new_value: bool);
    /// Notify the embedding layer that this `WebView`'s viewport geometry changed — its size, page
    /// or pinch zoom, or HiDPI scale — so it can refresh geometry, such as the accessibility root
    /// node, that the embedder derives from the viewport rather than from a pipeline update.
    fn notify_viewport_updated(&self);
}

/// What entity is reporting that a `Pipeline` has exited. Only when all have
/// done this will the renderer discard its details.
#[derive(Clone, Copy, Default, Deserialize, PartialEq, Serialize)]
pub struct PipelineExitSource(u8);

bitflags! {
    impl PipelineExitSource: u8 {
        const Script = 1 << 0;
        const Constellation = 1 << 1;
    }
}

/// A [`PinchZoomInfos`] for a root [`Pipeline`] of an [`WebView`]. For any [`Pipeline`]
/// that is not a root, it should follow the viewport description of its pipeline since
/// pinch-zoom and resizing due to overlay UIs are not applicable there.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct PinchZoomInfos {
    /// The zoom factor (or pinch-zoom).
    pub zoom_factor: Scale<f32, DevicePixel, DevicePixel>,

    /// The size relative to layout viewport.
    pub rect: Rect<f32, CSSPixel>,
}

impl PinchZoomInfos {
    /// New initial [`PinchZoomInfos`] without any pinch-zoom or resizing from a viewport size
    /// for a nested pipeline or newly initialized root pipeline.
    pub fn new_from_viewport_size(size: Size2D<f32, CSSPixel>) -> Self {
        Self {
            zoom_factor: Scale::identity(),
            rect: Rect::from_size(size),
        }
    }
}

#[cfg(test)]
mod tests {
    use smallvec::smallvec;
    use webrender_api::{IdNamespace, ImageDescriptorFlags, ImageFormat};

    use super::*;

    fn test_desc() -> ImageDescriptor {
        ImageDescriptor::new(4, 4, ImageFormat::R8, ImageDescriptorFlags::empty())
    }

    fn test_data(fill: u8) -> SerializableImageData {
        SerializableImageData::Raw(GenericSharedMemory::from_vec(vec![fill; 16]))
    }

    fn test_key(id: u32) -> ImageKey {
        ImageKey::new(IdNamespace(1), id)
    }

    #[test]
    fn coalescing_queue_replaces_superseded_updates_in_place() {
        let queue = CoalescingImageUpdateQueue::default();
        let pid = PainterId::next();
        let key_y = test_key(1);
        let key_u = test_key(2);

        let (pass1, wake1) = queue.intercept_updates(
            pid,
            smallvec![
                ImageUpdate::UpdateImage(key_y, test_desc(), test_data(1), None),
                ImageUpdate::UpdateImage(key_u, test_desc(), test_data(2), None),
            ],
        );
        assert!(pass1.is_empty());
        assert!(wake1);

        // Second frame arrives before consumption: overwrites both keys with no extra wakeup.
        let (pass2, wake2) = queue.intercept_updates(
            pid,
            smallvec![
                ImageUpdate::UpdateImage(key_y, test_desc(), test_data(10), None),
                ImageUpdate::UpdateImage(key_u, test_desc(), test_data(20), None),
            ],
        );
        assert!(pass2.is_empty());
        assert!(!wake2);

        let stats = queue.stats();
        assert_eq!(stats.enqueued, 4);
        assert_eq!(stats.replaced, 2);
        assert_eq!(stats.pending_keys, 2);

        let drained = queue.drain_ready(pid);
        assert_eq!(drained.len(), 2);
        for (key, _, data) in drained {
            let SerializableImageData::Raw(mem) = data else {
                panic!("expected raw data");
            };
            if key == key_y {
                assert_eq!(mem[0], 10);
            } else if key == key_u {
                assert_eq!(mem[0], 20);
            } else {
                panic!("unexpected key");
            }
        }
        assert_eq!(queue.stats().pending_keys, 0);
        assert_eq!(queue.stats().flushed, 2);
    }

    #[test]
    fn coalescing_queue_respects_add_and_delete_ordering() {
        let queue = CoalescingImageUpdateQueue::default();
        let pid = PainterId::next();
        let key = test_key(42);

        // AddImage passes through and blocks draining until Painter marks it added.
        let (pass_add, wake_add) = queue.intercept_updates(
            pid,
            smallvec![ImageUpdate::AddImage(key, test_desc(), test_data(1), false)],
        );
        assert_eq!(pass_add.len(), 1);
        assert!(!wake_add);

        let (pass_upd, wake_upd) = queue.intercept_updates(
            pid,
            smallvec![ImageUpdate::UpdateImage(key, test_desc(), test_data(2), None)],
        );
        assert!(pass_upd.is_empty());
        assert!(wake_upd);

        // While AddImage is in flight, drain_ready must not leak UpdateImage ahead of it.
        assert!(queue.drain_ready(pid).is_empty());
        assert_eq!(queue.stats().pending_keys, 1);

        // Once Painter processes AddImage, the staged update is unblocked.
        assert!(queue.mark_ordered_update_applied(pid, key));
        let drained = queue.drain_ready(pid);
        assert_eq!(drained.len(), 1);

        // DeleteImage drops any pending update immediately.
        queue.intercept_updates(
            pid,
            smallvec![ImageUpdate::UpdateImage(key, test_desc(), test_data(3), None)],
        );
        assert_eq!(queue.stats().pending_keys, 1);
        let (pass_del, _) =
            queue.intercept_updates(pid, smallvec![ImageUpdate::DeleteImage(key)]);
        assert_eq!(pass_del.len(), 1);
        assert_eq!(queue.stats().pending_keys, 0);
        assert!(queue.drain_ready(pid).is_empty());
    }
}
