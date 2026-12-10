/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use dom_struct::dom_struct;
use euclid::default::Size2D;
use html5ever::{LocalName, Prefix, local_name, ns};
use js::context::{JSContext, NoGC};
use js::rust::HandleObject;
use layout_api::{HTMLMediaData, MediaMetadata};
use net_traits::blob_url_store::UrlWithBlobClaim;
use net_traits::fetch::fetch_controller::FetchController;
use net_traits::image_cache::{
    ImageCache, ImageCacheResult, ImageOrMetadataAvailable, ImageResponse, PendingImageId,
};
use net_traits::request::{CredentialsMode, Destination, RequestBuilder, RequestId};
use net_traits::{
    CoreResourceThread, FetchMetadata, FetchResponseMsg, NetworkError, ResourceFetchTiming,
};
use pixels::{Snapshot, SnapshotAlphaMode, SnapshotPixelFormat};
use script_bindings::cell::DomRefCell;
use script_bindings::error::Fallible;
use servo_media::player::video::VideoFrame;
use servo_url::ServoUrl;
use style::attr::{AttrValue, LengthOrPercentageOrAuto};

use crate::dom::bindings::cell::AtomicSafeBorrowMut;
use crate::dom::bindings::callback::{RootedCallback, TracedCallback};
use crate::dom::bindings::codegen::GenericBindings::WindowBinding::WindowMethods;
use crate::dom::bindings::codegen::Bindings::PerformanceBinding::PerformanceMethods;
use crate::dom::bindings::codegen::Bindings::HTMLVideoElementBinding::{
    HTMLVideoElementMethods, VideoFrameCallbackMetadata, VideoFrameRequestCallback,
};
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::refcounted::Trusted;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::{DomRoot, LayoutDom};
use crate::dom::bindings::str::{DOMString, USVString};
use crate::dom::csp::{GlobalCspReporting, Violation};
use crate::dom::document::Document;
use crate::dom::element::attributes::storage::AttrRef;
use crate::dom::element::{AttributeMutation, Element};
use crate::dom::globalscope::GlobalScope;
use crate::dom::html::htmlmediaelement::{HTMLMediaElement, NetworkState, ReadyState};
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::node::{Node, NodeDamage, NodeTraits};
use crate::dom::performance::performanceresourcetiming::InitiatorType;
use crate::event_loop::document_loader::{LoadBlocker, LoadType};
use crate::fetch::fetch::RequestWithGlobalScope;
use crate::fetch::network_listener::{self, FetchResponseListener, ResourceTimingListener};
use crate::url::ensure_blob_referenced_by_url_is_kept_alive;

#[dom_struct]
pub(crate) struct HTMLVideoElement {
    htmlmediaelement: HTMLMediaElement,
    /// <https://html.spec.whatwg.org/multipage/#dom-video-videowidth>
    video_width: Cell<Option<u32>>,
    /// <https://html.spec.whatwg.org/multipage/#dom-video-videoheight>
    video_height: Cell<Option<u32>>,
    /// <https://html.spec.whatwg.org/multipage/#dom-video-poster>
    #[no_trace]
    poster_url: Mutex<Option<UrlWithBlobClaim>>,
    /// Incremented whenever tasks associated with this element are cancelled.
    generation_id: Cell<u32>,
    /// Load event blocker. Will block the load event while the poster frame
    /// is being fetched.
    load_blocker: DomRefCell<Option<LoadBlocker>>,
    /// A copy of the last frame
    #[no_trace]
    last_frame: DomRefCell<Option<VideoFrame>>,
    /// Count of frames presented to the user — feeds getVideoPlaybackQuality
    /// and rVFC metadata. Incremented from playback_video_frame_updated.
    total_video_frames: Cell<u32>,
    last_presented_wall: Cell<f64>,
    last_presented_count: Cell<u32>,
    /// Registered video-frame callbacks (rVFC): (handle, callback) pairs.
    video_frame_callbacks: DomRefCell<Vec<(u32, TracedCallback<VideoFrameRequestCallback>)>>,
    video_frame_callback_next_handle: Cell<u32>,
    #[cfg(feature = "webgpu")]
    #[conditional_malloc_size_of]
    /// Planar texture for WebGPU
    planar_texture: DomRefCell<Option<Rc<crate::dom::gpuexternaltexture::PlanarTexture>>>,
}

impl HTMLVideoElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> HTMLVideoElement {
        HTMLVideoElement {
            htmlmediaelement: HTMLMediaElement::new_inherited(local_name, prefix, document),
            video_width: Cell::new(None),
            video_height: Cell::new(None),
            poster_url: Default::default(),
            generation_id: Cell::new(0),
            load_blocker: Default::default(),
            last_frame: Default::default(),
            total_video_frames: Cell::new(0),
            last_presented_wall: Cell::new(0.0),
            last_presented_count: Cell::new(0),
            video_frame_callbacks: Default::default(),
            video_frame_callback_next_handle: Cell::new(0),
            #[cfg(feature = "webgpu")]
            planar_texture: DomRefCell::new(None),
        }
    }

    pub(crate) fn new(
        cx: &mut JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<HTMLVideoElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(HTMLVideoElement::new_inherited(
                local_name, prefix, document,
            )),
            document,
            proto,
        )
    }

    pub(crate) fn get_video_width(&self) -> Option<u32> {
        self.video_width.get()
    }

    pub(crate) fn get_video_height(&self) -> Option<u32> {
        self.video_height.get()
    }

    pub(crate) fn set_natural_dimensions(
        &self,
        no_gc: &NoGC,
        width: Option<u32>,
        height: Option<u32>,
    ) -> bool {
        if self.video_width.get() == width && self.video_height.get() == height {
            return false;
        }

        self.video_width.set(width);
        self.video_height.set(height);

        self.upcast::<Node>().dirty(no_gc, NodeDamage::Other);
        true
    }

    /// Gets the copy of the video frame at the current playback position,
    /// if that is available, or else (e.g. when the video is seeking or buffering)
    /// its previous appearance, if any.
    pub(crate) fn get_current_frame_data(&self) -> Option<Snapshot> {
        let frame = self.htmlmediaelement.get_current_frame();
        if frame.is_some() {
            *self.last_frame.borrow_mut() = frame;
        }

        match self.last_frame.borrow().as_ref() {
            Some(frame) => {
                let size = Size2D::new(frame.get_width() as u32, frame.get_height() as u32);
                if frame.is_nv12() {
                    // NV12 frames have no raw BGRA data — convert in software
                    // (BT.601 limited range, the gstreamer NV12 default).
                    // Requesting raw data of an NV12 frame hits unreachable!()
                    // in get_data() (the createImageBitmap-from-video crash).
                    let (y, uv) = frame.get_nv12_planes();
                    let w = frame.get_width() as usize;
                    let h = frame.get_height() as usize;
                    let mut bgra = Vec::with_capacity(w * h * 4);
                    for row in 0..h {
                        for col in 0..w {
                            let yv = y[row * w + col] as f32;
                            let uv_row = (row / 2) * w + (col / 2) * 2;
                            let cb = uv[uv_row] as f32 - 128.0;
                            let cr = uv[uv_row + 1] as f32 - 128.0;
                            let luma = 1.164 * (yv - 16.0);
                            let r = (luma + 1.596 * cr).clamp(0.0, 255.0) as u8;
                            let g = (luma - 0.813 * cr - 0.391 * cb).clamp(0.0, 255.0) as u8;
                            let b = (luma + 2.018 * cb).clamp(0.0, 255.0) as u8;
                            bgra.extend_from_slice(&[b, g, r, 255]);
                        }
                    }
                    let alpha_mode = SnapshotAlphaMode::Transparent {
                        premultiplied: false,
                    };
                    Some(Snapshot::from_vec(
                        size.cast(),
                        SnapshotPixelFormat::BGRA,
                        alpha_mode,
                        bgra,
                    ))
                } else if !frame.is_gl_texture() {
                    let alpha_mode = SnapshotAlphaMode::Transparent {
                        premultiplied: false,
                    };

                    Some(Snapshot::from_vec(
                        size.cast(),
                        SnapshotPixelFormat::BGRA,
                        alpha_mode,
                        frame.get_data().to_vec(),
                    ))
                } else {
                    // XXX(victor): here we only have the GL texture ID.
                    Some(Snapshot::cleared(size.cast()))
                }
            },
            None => None,
        }
    }

    #[cfg(feature = "webgpu")]
    pub(crate) fn planar_video_for_webgpu(
        &self,
        device: &crate::dom::types::GPUDevice,
    ) -> Fallible<(
        Size2D<u32>,
        Option<Rc<crate::dom::gpuexternaltexture::PlanarTexture>>,
    )> {
        use crate::dom::gpuexternaltexture::PlanarTexture;
        // 1. If source is not origin-clean, throw a SecurityError and return.
        if !self.origin_is_clean() {
            return Err(script_bindings::error::Error::Security(Some(
                "Source is not origin-clean".to_string(),
            )));
        }
        // 2. Let usability be ? check the usability of the image argument(source).
        if !self.is_usable() {
            // 3. If usability is not good:
            // Generate a validation error.
            // Return an invalidated GPUExternalTexture.
            Ok((Size2D::zero(), None))
        } else {
            // 4. Let data be the result of converting the current image contents of source into the color space descriptor.colorSpace with unpremultiplied alpha.
            let mut planar_texture = self.planar_texture.borrow_mut();
            match planar_texture.as_ref() {
                Some(planar_texture) => {
                    if planar_texture.is_expired() &&
                        let Some(snapshot) = self.get_current_frame_data()
                    {
                        planar_texture.update(snapshot);
                    }
                },
                None => {
                    *planar_texture = self.get_current_frame_data().map(|snapshot| {
                        Rc::new(PlanarTexture::new(device.channel(), device, snapshot))
                    });
                },
            };
            Ok((
                planar_texture
                    .as_ref()
                    .map(|pt| pt.size())
                    .unwrap_or_default(),
                planar_texture.as_ref().cloned(),
            ))
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#poster-frame>
    fn update_poster_frame(&self, cx: &mut JSContext, poster_attribute: Option<&str>) {
        // Step 1. If there is an existing instance of this algorithm running
        // for this video element, abort that instance of this algorithm without
        // changing the poster frame.
        self.generation_id.set(self.generation_id.get() + 1);

        // Step 2. If the poster attribute's value is the empty string or
        // if the attribute is absent, then there is no poster frame; return.
        *self.poster_url.lock().unwrap() = None;
        let Some(url) = poster_attribute.filter(|poster_attribute| !poster_attribute.is_empty())
        else {
            self.htmlmediaelement.set_poster_frame(cx.no_gc(), None);
            return;
        };

        // Step 3. Let url be the result of encoding-parsing a URL given
        // the poster attribute's value, relative to the element's node
        // document.
        // Step 4. If url is failure, then return. There is no poster frame.
        let global = self.owner_global();
        let Ok(poster_url) = self
            .owner_document()
            .encoding_parse_a_url(url)
            .map(|url| ensure_blob_referenced_by_url_is_kept_alive(&global, url))
        else {
            self.htmlmediaelement.set_poster_frame(cx.no_gc(), None);
            return;
        };
        *self.poster_url.lock().unwrap() = Some(poster_url.clone());

        // We use the image cache for poster frames so we save as much
        // network activity as possible.
        let window = self.owner_window();
        let image_cache = window.image_cache();
        let cache_result = image_cache.get_cached_image_status(
            poster_url.url(),
            window.origin().immutable(),
            None,
        );

        let id = match cache_result {
            ImageCacheResult::Available(ImageOrMetadataAvailable::ImageAvailable {
                image,
                url,
                ..
            }) => {
                self.process_image_response(cx, ImageResponse::Loaded(image, url));
                return;
            },
            ImageCacheResult::Available(ImageOrMetadataAvailable::MetadataAvailable(_, id)) => id,
            ImageCacheResult::ReadyForRequest(id) => {
                self.do_fetch_poster_frame(cx, poster_url, id);
                id
            },
            ImageCacheResult::FailedToLoadOrDecode => {
                self.process_image_response(cx, ImageResponse::FailedToLoadOrDecode);
                return;
            },
            ImageCacheResult::Pending(id) => id,
        };

        let trusted_node = Trusted::new(self);
        let generation = self.generation_id();
        window.register_image_cache_listener(id, move |response, cx| {
            let element = trusted_node.root();

            // Ignore any image response for a previous request that has been discarded.
            if generation != element.generation_id() {
                return;
            }
            element.process_image_response(cx, response.response);
        });
    }

    /// <https://html.spec.whatwg.org/multipage/#poster-frame>
    fn do_fetch_poster_frame(
        &self,
        cx: &mut JSContext,
        poster_url: UrlWithBlobClaim,
        id: PendingImageId,
    ) {
        // Step 5. Let request be a new request whose URL is url, client is the element's node
        // document's relevant settings object, destination is "image", initiator type is "video",
        // credentials mode is "include", and whose use-URL-credentials flag is set.
        let document = self.owner_document();
        let global = self.owner_global();
        let request = RequestBuilder::new(
            Some(document.webview_id()),
            poster_url.clone(),
            global.get_referrer(),
        )
        .destination(Destination::Image)
        .credentials_mode(CredentialsMode::Include)
        .use_url_credentials(true)
        .with_global_scope(&global);

        // Step 6. Fetch request. This must delay the load event of the element's node document.
        // This delay must be independent from the ones created by HTMLMediaElement during
        // its media load algorithm, otherwise a code like
        // <video poster="poster.png"></video>
        // (which triggers no media load algorithm unless a explicit call to .load() is done)
        // will block the document's load event forever.
        let blocker = &self.load_blocker;
        LoadBlocker::terminate(cx, blocker);
        let document = self.owner_document();
        *blocker.safe_borrow_mut(cx.no_gc()) = Some(LoadBlocker::new(
            &document,
            LoadType::Image(poster_url.url()),
        ));

        let context = PosterFrameFetchContext::new(
            self,
            poster_url.url(),
            id,
            request.id,
            self.global().core_resource_thread(),
        );
        self.owner_document().fetch_background(request, context);
    }

    fn generation_id(&self) -> u32 {
        self.generation_id.get()
    }

    /// <https://html.spec.whatwg.org/multipage/#poster-frame>
    fn process_image_response(&self, cx: &mut JSContext, response: ImageResponse) {
        // Step 7. If an image is thus obtained, the poster frame is that image.
        // Otherwise, there is no poster frame.
        match response {
            ImageResponse::Loaded(image, url) => {
                debug!("Loaded poster image for video element: {:?}", url);
                match image.as_raster_image() {
                    Some(image) => self
                        .htmlmediaelement
                        .set_poster_frame(cx.no_gc(), Some(image)),
                    None => warn!("Vector images are not yet supported in video poster"),
                }
                LoadBlocker::terminate(cx, &self.load_blocker);
            },
            ImageResponse::MetadataLoaded(..) => {},
            // The image cache may have loaded a placeholder for an invalid poster url
            ImageResponse::FailedToLoadOrDecode => {
                self.htmlmediaelement.set_poster_frame(cx.no_gc(), None);
                // A failed load should unblock the document load.
                LoadBlocker::terminate(cx, &self.load_blocker);
            },
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#check-the-usability-of-the-image-argument>
    pub(crate) fn is_usable(&self) -> bool {
        !matches!(
            self.htmlmediaelement.get_ready_state(),
            ReadyState::HaveNothing | ReadyState::HaveMetadata
        )
    }

    /// Called once per presented video frame from playback_video_frame_updated.
    /// Counts the frame for getVideoPlaybackQuality and fires any registered
    /// video-frame callbacks with spec-shaped metadata. Callbacks are one-shot
    /// per the rVFC spec: each fires once and is removed; scripts re-register
    /// from inside the callback for continuous notification.
    pub(crate) fn total_presented_frames(&self) -> u32 {
        self.total_video_frames.get()
    }

    pub(crate) fn on_frame_presented(
        &self,
        cx: &mut js::context::JSContext,
        media_time: f64,
        presented_wall: f64,
    ) {
        let presented = self.total_video_frames.get() + 1;
        self.total_video_frames.set(presented);
        // True per-frame cadence, tracked on every presented frame whether
        // or not callbacks are registered: measuring only across frames that
        // happened to dispatch callbacks folds registration gaps and skipped
        // frames into one bogus "interval". Wall-clock domain — intervals
        // are timeline-independent.
        let frame_count_delta = presented.saturating_sub(self.last_presented_count.get()).max(1);
        let wall_delta_ms = if self.last_presented_wall.get() > 0.0 && presented_wall > 0.0 {
            (presented_wall - self.last_presented_wall.get()) * 1000.0
        } else {
            0.0
        };
        let cadence_ms = if wall_delta_ms > 0.0 {
            (wall_delta_ms / frame_count_delta as f64).min(1000.0)
        } else {
            16.7
        };
        self.last_presented_wall.set(presented_wall);
        self.last_presented_count.set(presented);
        if self.video_frame_callbacks.borrow().is_empty() {
            return;
        }
        // Snapshot the handles pending for this frame, but leave the
        // callbacks in the traced queue until just before each invocation:
        // removing them all upfront would unroot the later ones for the
        // duration of the first callback's execution (GC hazard), and
        // cancelVideoFrameCallback must be able to withdraw not-yet-fired
        // callbacks. Re-registrations inside a callback land in the queue
        // with fresh handles not in this snapshot, correctly deferring them
        // to the next frame per spec.
        let pending_handles: Vec<u32> = self
            .video_frame_callbacks
            .borrow()
            .iter()
            .map(|(handle, _)| *handle)
            .collect();
        let now_ms: f64 = {
            let perf = self
                .global()
                .downcast::<crate::dom::window::Window>()
                .map(|w| w.Performance(cx));
            match perf {
                Some(p) => {
                    let v: f64 = *p.Now();
                    v
                },
                None => 0.0,
            }
        };
        // Lag-correct the timestamp: players measure cadence from
        // presentationTime, and sampling performance.now() at task execution
        // bakes script-thread scheduling jitter (measured: 3.9-29.6ms spread)
        // into every interval — a permanent phantom erratic-presentation
        // signal. The presenter timestamps the actual render instant in
        // wall-clock seconds; subtracting the elapsed lag restores the true
        // presentation time on the performance timeline.
        let presentation_ms = if presented_wall > 0.0 {
            let now_wall = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs_f64())
                .unwrap_or(0.0);
            now_ms - (now_wall - presented_wall).max(0.0) * 1000.0
        } else {
            now_ms
        };
        let width = self.video_width.get().unwrap_or(0);
        let height = self.video_height.get().unwrap_or(0);
        // expectedDisplayTime approximates when the next frame should
        // appear: one frame interval out from this one, using the true
        // per-frame cadence measured across all presented frames (see
        // above). Computed once per frame — every callback for the same
        // frame must see the same metadata.
        let interval = cadence_ms;
        for handle in pending_handles {
            let callback = {
                let mut queue = self.video_frame_callbacks.borrow_mut();
                let position = queue.iter().position(|(h, _)| *h == handle);
                position.map(|index| queue.remove(index).1)
            };
            let Some(callback) = callback else {
                // Cancelled by an earlier callback for this same frame.
                continue;
            };
            let metadata = VideoFrameCallbackMetadata {
                presentationTime: script_bindings::num::Finite::wrap(presentation_ms),
                expectedDisplayTime: script_bindings::num::Finite::wrap(
                    presentation_ms + interval,
                ),
                width,
                height,
                mediaTime: script_bindings::num::Finite::wrap(media_time),
                presentedFrames: presented,
            };
            let _ = callback.Call__(
                cx,
                script_bindings::num::Finite::wrap(now_ms),
                &metadata,
                crate::dom::bindings::callback::ExceptionHandling::Report,
            );
        }
    }

    pub(crate) fn origin_is_clean(&self) -> bool {
        self.htmlmediaelement.origin_is_clean()
    }

    pub(crate) fn is_network_state_empty(&self) -> bool {
        self.htmlmediaelement.network_state() == NetworkState::Empty
    }
}

impl HTMLVideoElementMethods<crate::DomTypeHolder> for HTMLVideoElement {
    // <https://html.spec.whatwg.org/multipage/#dom-video-width>
    make_dimension_uint_getter!(Width, "width");

    // <https://html.spec.whatwg.org/multipage/#dom-video-width>
    make_dimension_uint_setter!(SetWidth, "width");

    // <https://html.spec.whatwg.org/multipage/#dom-video-height>
    make_dimension_uint_getter!(Height, "height");

    // <https://html.spec.whatwg.org/multipage/#dom-video-height>
    make_dimension_uint_setter!(SetHeight, "height");

    /// <https://html.spec.whatwg.org/multipage/#dom-video-videowidth>
    fn VideoWidth(&self) -> u32 {
        if self.htmlmediaelement.get_ready_state() == ReadyState::HaveNothing {
            return 0;
        }
        self.video_width.get().unwrap_or(0)
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-video-videoheight>
    fn VideoHeight(&self) -> u32 {
        if self.htmlmediaelement.get_ready_state() == ReadyState::HaveNothing {
            return 0;
        }
        self.video_height.get().unwrap_or(0)
    }

    // https://html.spec.whatwg.org/multipage/#dom-video-poster
    make_url_getter!(Poster, "poster");

    // https://html.spec.whatwg.org/multipage/#dom-video-poster
    make_url_setter!(SetPoster, "poster");

    // For testing purposes only. This is not an event from
    // https://html.spec.whatwg.org/multipage/#dom-video-poster
    event_handler!(postershown, GetOnpostershown, SetOnpostershown);

    /// <https://w3c.github.io/media-playback-quality/#dom-htmlvideoelement-getvideoplaybackquality>
    fn GetVideoPlaybackQuality(
        &self,
        cx: &mut js::context::JSContext,
    ) -> DomRoot<super::videoplaybackquality::VideoPlaybackQuality> {
        // Players (twitch, youtube) poll this on a timer to measure
        // presentation health. Spec snapshot semantics: a fresh object
        // per call, counters frozen at capture time.
        super::videoplaybackquality::VideoPlaybackQuality::new(cx, self)
    }

    /// <https://w3c.github.io/video-animator-integration/#dom-htmlvideoelement-requestvideoframecallback>
    fn RequestVideoFrameCallback(&self, callback: RootedCallback<VideoFrameRequestCallback>) -> u32 {
        let handle = self.video_frame_callback_next_handle.get() + 1;
        self.video_frame_callback_next_handle.set(handle);
        self.video_frame_callbacks
            .borrow_mut()
            .push((handle, callback.to_traced()));
        handle
    }

    /// <https://w3c.github.io/video-animator-integration/#dom-htmlvideoelement-cancelvideoframecallback>
    fn CancelVideoFrameCallback(&self, handle: u32) {
        self.video_frame_callbacks
            .borrow_mut()
            .retain(|(h, _)| *h != handle);
    }
}

impl VirtualMethods for HTMLVideoElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<HTMLMediaElement>() as &dyn VirtualMethods)
    }

    fn attribute_mutated(
        &self,
        cx: &mut JSContext,
        attr: AttrRef<'_>,
        mutation: AttributeMutation,
    ) {
        self.super_type()
            .unwrap()
            .attribute_mutated(cx, attr, mutation);

        if attr.local_name() == &local_name!("poster") {
            if let Some(new_value) = mutation.new_value(attr) {
                self.update_poster_frame(cx, Some(&new_value))
            } else {
                self.update_poster_frame(cx, None)
            }
        };
    }

    fn attribute_affects_presentational_hints(&self, attr: AttrRef<'_>) -> bool {
        match attr.local_name() {
            &local_name!("width") | &local_name!("height") => true,
            _ => self
                .super_type()
                .unwrap()
                .attribute_affects_presentational_hints(attr),
        }
    }

    fn parse_plain_attribute(&self, name: &LocalName, value: DOMString) -> AttrValue {
        match name {
            &local_name!("width") | &local_name!("height") => {
                AttrValue::from_dimension(value.into())
            },
            _ => self
                .super_type()
                .unwrap()
                .parse_plain_attribute(name, value),
        }
    }
}

struct PosterFrameFetchContext {
    /// Reference to the script thread image cache.
    image_cache: Arc<dyn ImageCache>,
    /// The element that initiated the request.
    elem: Trusted<HTMLVideoElement>,
    /// The cache ID for this request.
    id: PendingImageId,
    /// True if this response is invalid and should be ignored.
    cancelled: bool,
    /// Url for the resource
    url: ServoUrl,
    /// A [`FetchController`] for this request.
    fetch_controller: FetchController,
}

impl FetchResponseListener for PosterFrameFetchContext {
    fn process_request_body(&mut self, _: &GlobalScope, _: RequestId) {
        self.fetch_controller.ignore()
    }

    fn process_response(
        &mut self,
        _: &mut JSContext,
        _: &GlobalScope,
        request_id: RequestId,
        metadata: Result<FetchMetadata, NetworkError>,
    ) {
        // A network error is already handled in `notify_pending_response`,
        // so no need to start the abort procedure.
        let status_is_bad = metadata
            .as_ref()
            .is_ok_and(|fetch_metadata| !fetch_metadata.metadata().status.in_range(200..300));

        self.image_cache.notify_pending_response(
            self.id,
            FetchResponseMsg::ProcessResponse(request_id, metadata),
        );

        if status_is_bad {
            self.cancelled = true;
            self.fetch_controller.abort();
        }
    }

    fn process_response_chunk(
        &mut self,
        _: &mut JSContext,
        _: &GlobalScope,
        request_id: RequestId,
        payload: Bytes,
    ) {
        if self.cancelled {
            // An error was received previously, skip processing the payload.
            return;
        }

        self.image_cache.notify_pending_response(
            self.id,
            FetchResponseMsg::ProcessResponseChunk(request_id, payload),
        );
    }

    fn process_response_eof(
        self,
        cx: &mut JSContext,
        global: &GlobalScope,
        request_id: RequestId,
        response: Result<(), NetworkError>,
        timing: ResourceFetchTiming,
    ) {
        self.image_cache.notify_pending_response(
            self.id,
            FetchResponseMsg::ProcessResponseEOF(request_id, response.clone(), timing.clone()),
        );
        network_listener::submit_timing(cx, global, &self, &response, &timing);
    }

    fn process_csp_violations(
        &mut self,
        cx: &mut JSContext,
        global: &GlobalScope,
        _request_id: RequestId,
        violations: Vec<Violation>,
    ) {
        global.report_csp_violations(cx, violations, None, None);
    }

    fn process_content_length(&mut self, request_id: RequestId, size: usize) {
        self.image_cache.notify_pending_response(
            self.id,
            FetchResponseMsg::ProcessContentLength(request_id, size),
        );
    }
}

impl ResourceTimingListener for PosterFrameFetchContext {
    fn resource_timing_information(&self) -> (InitiatorType, ServoUrl) {
        let initiator_type =
            InitiatorType::LocalName(self.elem.root().upcast::<Element>().local_name().clone());
        (initiator_type, self.url.clone())
    }
}

impl PosterFrameFetchContext {
    fn new(
        elem: &HTMLVideoElement,
        url: ServoUrl,
        id: PendingImageId,
        request_id: RequestId,
        core_resource_thread: CoreResourceThread,
    ) -> PosterFrameFetchContext {
        let window = elem.owner_window();
        PosterFrameFetchContext {
            image_cache: window.image_cache(),
            elem: Trusted::new(elem),
            id,
            cancelled: false,
            url,
            fetch_controller: FetchController::new(request_id, false, core_resource_thread),
        }
    }
}

impl LayoutDom<'_, HTMLVideoElement> {
    pub(crate) fn data(self) -> HTMLMediaData {
        let video = self.unsafe_get();

        // Get the current frame being rendered.
        let current_frame = video.htmlmediaelement.get_current_frame_to_present();

        // This value represents the natural width and height of the video.
        // It may exist even if there is no current frame (for example, after the
        // metadata of the video is loaded).
        let metadata = video
            .get_video_width()
            .zip(video.get_video_height())
            .map(|(width, height)| MediaMetadata { width, height });

        HTMLMediaData {
            current_frame,
            metadata,
            poster_or_src_url: if video.htmlmediaelement.show_poster() {
                // Read on the layout thread while the script thread can write
                // concurrently; the Mutex serializes the two instead of
                // panicking the way the old AtomicRefCell did (the ebay-class
                // `atomic_refcell: already immutably borrowed` crash).
                video
                    .poster_url
                    .lock()
                    .unwrap()
                    .as_ref()
                    .map(|url| url.url())
            } else {
                video.htmlmediaelement.current_src_url()
            },
        }
    }

    pub(crate) fn width(self) -> LengthOrPercentageOrAuto {
        self.upcast::<Element>()
            .get_attr_for_layout(&ns!(), &local_name!("width"))
            .map(AttrValue::as_dimension)
            .cloned()
            .unwrap_or(LengthOrPercentageOrAuto::Auto)
    }

    pub(crate) fn height(self) -> LengthOrPercentageOrAuto {
        self.upcast::<Element>()
            .get_attr_for_layout(&ns!(), &local_name!("height"))
            .map(AttrValue::as_dimension)
            .cloned()
            .unwrap_or(LengthOrPercentageOrAuto::Auto)
    }
}
