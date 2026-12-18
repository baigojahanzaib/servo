/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::{Cell, LazyCell, RefCell};
use std::collections::hash_map::Entry;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::Sender;
use dpi::PhysicalSize;
use embedder_traits::{
    HorizontalWheelInputState, InputEvent, InputEventAndId, InputEventId, InputEventResult,
    PaintHitTestResult,
    ScreenshotCaptureError, ScreenshotReadiness, Scroll, ViewportDetails, WebViewPoint, WebViewRect,
};
use euclid::{Point2D, Rect, Scale, Size2D};
use gleam::gl::RENDERER;
use image::RgbaImage;
use log::{debug, error, info, warn};
use media::WindowGLContext;
use paint_api::display_list::{
    PaintDisplayListInfo, PaintTimingInfo, PaintTimingReport, ScrollType,
};
use paint_api::rendering_context::RenderingContext;
use paint_api::viewport_description::ViewportDescription;
use paint_api::{
    CoalescingImageUpdateQueue, ImageUpdate, PaintProxy, PipelineExitSource, SendableFrameTree,
    SerializableDisplayListPayload, SerializableImageData, WebRenderExternalImageHandlers,
    WebRenderImageHandlerType, WebViewTrait,
};
use profile_traits::time::{ProfilerCategory, ProfilerChan};
use profile_traits::time_profile;
use rustc_hash::{FxHashMap, FxHashSet};
use servo_base::Epoch;
use servo_base::cross_process_instant::CrossProcessInstant;
use servo_base::generic_channel::{GenericReceiver, GenericSharedMemory};
use servo_base::id::{PainterId, PipelineId, WebViewId};
use servo_base::threadboost::{BoostAffinity, ThreadPriority};
use servo_config::{opts, pref};
use servo_constellation_traits::{EmbedderToConstellationMessage, PaintMetricEvent};
use servo_geometry::DeviceIndependentPixel;
use smallvec::SmallVec;
use style_traits::CSSPixel;
use webrender::{
    MemoryReport, ONE_TIME_USAGE_HINT, RenderApi, RenderBackendHooks, ResourceUpdate,
    SceneBuilderHooks, ShaderPrecacheFlags, Transaction, UploadMethod,
};
use webrender_api::units::{
    DevicePixel, DevicePoint, LayoutPoint, LayoutRect, LayoutSize, LayoutTransform,
    LayoutVector2D, WorldPoint,
};
use webrender_api::{
    self, BuiltDisplayList, BuiltDisplayListDescriptor, ColorF, DirtyRect, DisplayListPayload,
    DocumentId, DynamicProperties, Epoch as WebRenderEpoch, ExternalScrollId, FontInstanceFlags,
    FontInstanceKey, FontInstanceOptions, FontInstancePlatformOptions, FontKey, FontVariation,
    ImageData, ImageKey, NativeFontHandle, PipelineId as WebRenderPipelineId, PropertyBinding,
    PropertyBindingKey, PropertyValue, ReferenceFrameKind, RenderReasons, SampledScrollOffset,
    SpaceAndClipInfo, SpatialId, TransformStyle,
};
use wr_malloc_size_of::MallocSizeOfOps;

use crate::Paint;
use crate::paint::{RepaintReason, WebRenderDebugOption};
use crate::paint_thread::{ExternalImageHandlerInputs, PaintThreadHandle};
use crate::refresh_driver::{AnimationRefreshDriverObserver, BaseRefreshDriver};
use crate::render_notifier::RenderNotifier;
use crate::screenshot::ScreenshotTaker;
use crate::web_content_animation::WebContentAnimator;
#[cfg(feature = "webgl")]
use crate::webrender_external_images::WebGLExternalImages;
use crate::webview_renderer::{PinchZoomResult, ScrollResult, UnknownWebView, WebViewRenderer};

/// A [`Painter`] is responsible for all of the painting to a particular [`RenderingContext`].
/// This holds all of the WebRender specific data structures and state necessary for painting
/// and handling events that happen to `WebView`s that use a particular [`RenderingContext`].
/// Notable is that a [`Painter`] might be responsible for painting more than a single
/// [`WebView`] as long as they share the same [`RenderingContext`].
///
/// Each [`Painter`] also has its own [`RefreshDriver`] as well, which may be shared with
/// other [`Painter`]s. It's up to the embedder to decide which [`RefreshDriver`]s are associated
/// with a particular [`RenderingContext`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VideoFrameInFlight {
    Idle,
    /// Transaction submitted to WebRender; waiting for `NewWebRenderFrameReady`
    /// (`pending_frames == 0`) to confirm publication.
    AwaitingPublish,
    /// WebRender published the frame; waiting for paint-thread generation >= target
    /// (async mode) or the next synchronous `renderer.render()` (sync mode) to finish.
    AwaitingRender(usize),
}

pub(crate) struct Painter {
    /// The [`RenderingContext`] instance that webrender targets, which is the viewport.
    pub(crate) rendering_context: Rc<dyn RenderingContext>,

    /// The ID of this painter.
    pub(crate) painter_id: PainterId,

    /// Our [`WebViewRenderer`]s, one for every `WebView`.
    pub(crate) webview_renderers: FxHashMap<WebViewId, WebViewRenderer>,

    /// Tracks whether or not the view needs to be repainted.
    pub(crate) needs_repaint: Cell<RepaintReason>,

    /// The number of frames pending to receive from WebRender.
    pub(crate) pending_frames: Cell<usize>,

    /// The [`BaseRefreshDriver`] which manages the painting of `WebView`s during animations.
    refresh_driver: Rc<BaseRefreshDriver>,

    /// A [`RefreshDriverObserver`] for WebView content animations.
    animation_refresh_driver_observer: Rc<AnimationRefreshDriverObserver>,

    /// The WebRender [`RenderApi`] interface used to communicate with WebRender.
    pub(crate) webrender_api: RenderApi,

    /// The active webrender document.
    pub(crate) webrender_document: DocumentId,

    /// The webrender renderer.
    pub(crate) webrender_renderer: Option<webrender::Renderer>,

    /// A handle to the paint thread that owns the WebRender [`Renderer`] and
    /// GL context, when rendering happens off the UI thread. When this is
    /// `Some`, `webrender_renderer` is `None` and all GL operations are
    /// performed on the paint thread.
    pub(crate) paint_thread: RefCell<Option<PaintThreadHandle>>,

    /// The WebRender epochs of all pipelines as of the last completed frame
    /// rendered on the paint thread.
    pub(crate) last_frame_epochs: RefCell<FxHashMap<WebRenderPipelineId, WebRenderEpoch>>,

    /// The generation of the most recently requested asynchronous frame render.
    pub(crate) paint_thread_requested_generation: Cell<usize>,

    /// The generation of the most recently consumed paint thread frame.
    pub(crate) paint_thread_consumed_generation: Cell<usize>,

    /// The most recently consumed paint thread frame, kept imported as a
    /// texture in the embedder's rendering context. In asynchronous mode this
    /// is re-blitted into the frame target whenever no newer frame has
    /// completed, because double-buffered embedder contexts swap the blitted
    /// content away on present.
    #[allow(clippy::type_complexity)]
    pub(crate) parked_frame_texture: RefCell<
        Option<(
            surfman::SurfaceTexture,
            u32,
            euclid::default::Size2D<i32>,
            gleam::gl::GLsync,
        )>,
    >,

    /// Previously parked paint-thread textures awaiting their consumer-side GL
    /// fence sync to signal before being destroyed and recycled back to the swap
    /// chain. Eliminates synchronous `glFinish()` stalls on the UI thread.
    retiring_frame_textures: RefCell<std::collections::VecDeque<(surfman::SurfaceTexture, gleam::gl::GLsync)>>,

    /// The GL bindings for webrender
    webrender_gl: Rc<dyn gleam::gl::Gl>,

    /// The last position in the rendered view that the mouse moved over. This becomes `None`
    /// when the mouse leaves the rendered view.
    pub(crate) last_mouse_move_position: Option<DevicePoint>,

    /// A [`ScreenshotTaker`] responsible for handling all screenshot requests.
    pub(crate) screenshot_taker: ScreenshotTaker,

    /// A [`FrameRequestDelayer`] which is used to wait for canvas image updates to
    /// arrive before requesting a new frame, as these happen asynchronously with
    /// `ScriptThread` display list construction.
    pub(crate) frame_delayer: FrameDelayer,

    /// The channel on which messages can be sent to the constellation.
    embedder_to_constellation_sender: Sender<EmbedderToConstellationMessage>,

    /// A cache that stores data for all animating images uploaded to WebRender. This is used
    /// for animated images, which only need to update their offset in the data.
    animation_image_cache: FxHashMap<ImageKey, Arc<Vec<u8>>>,

    /// A [`WebContentAnimator`] used to manage web content-derived animations. Currently this only
    /// manages blinking caret animations.
    web_content_animator: WebContentAnimator,

    /// A counter used to generate new property binding keys for [`WebView`]s.
    property_binding_key_counter: Cell<u64>,

    /// Timestamp of the last `RenderAsync` dispatched to the paint thread, used to pace
    /// async rasterization to the display frame interval (~60 Hz) instead of burning
    /// back-to-back renders at 200-370 Hz.
    last_async_render_start: Cell<Option<Instant>>,

    /// Shared per-image-key replacement queue for epoch-less video/streaming image updates.
    coalesced_image_updates: Arc<CoalescingImageUpdateQueue>,

    /// Backpressure state for coalesced video-frame transactions:
    /// `Idle -> AwaitingPublish -> AwaitingRender(target_gen) -> Idle`.
    video_frame_in_flight: Cell<VideoFrameInFlight>,

    /// A sender for messages back to `Paint`, used to arm the one-shot timer
    /// that flushes display lists deferred by the churn rate-limiter.
    paint_proxy: PaintProxy,

    /// Whether a deferred-display-list flush timer is already armed. Reset when
    /// the flush runs; while armed, additional deferrals only replace their
    /// pipeline stashes (which is the coalescing behavior the limiter wants).
    deferred_flush_pending: Cell<bool>,
}

impl Drop for Painter {
    fn drop(&mut self) {
        // Destroy the parked frame texture and return its surface to the swap
        // chain before the paint thread is shut down, so that the surface is
        // properly destroyed with the paint thread's device and context rather
        // than panicking in the surfman renderbuffers drop handler.
        self.drain_retiring_frame_textures(true);

        if let Some((surface_texture, _, _, sync)) = self.parked_frame_texture.borrow_mut().take() {
            if let Err(error) = self.rendering_context.make_current() {
                error!("Failed to make the rendering context current: {error:?}");
            }
            if !sync.is_null() {
                let _ = self.webrender_gl.client_wait_sync(
                    sync,
                    gleam::gl::SYNC_FLUSH_COMMANDS_BIT,
                    100_000_000,
                );
                self.webrender_gl.delete_sync(sync);
            }
            if let Some(surface) = self.rendering_context.destroy_texture(surface_texture) {
                if let Some(paint_thread) = self.paint_thread.borrow().as_ref() {
                    use surfman::chains::SwapChainAPI;
                    paint_thread.swap_chain().recycle_surface(surface);
                }
            }
        }

        self.webrender_api.stop_render_backend();
        self.webrender_api.shut_down(true);

        if let Some(mut paint_thread) = self.paint_thread.borrow_mut().take() {
            paint_thread.shutdown();
        }

        if let Some(renderer) = self.webrender_renderer.take() {
            if let Err(error) = self.rendering_context.make_current() {
                error!("Failed to make the rendering context current: {error:?}");
            }
            renderer.deinit();
        }
    }
}

impl Painter {
    pub(crate) fn new(rendering_context: Rc<dyn RenderingContext>, paint: &Paint) -> Self {
        let painter_id = PainterId::next();
        let embedder_to_constellation_sender = paint.embedder_to_constellation_sender.clone();
        let timer_refresh_driver = LazyCell::default();
        let refresh_driver = Rc::new(BaseRefreshDriver::new(
            paint.event_loop_waker.clone_box(),
            rendering_context.refresh_driver(),
            &timer_refresh_driver,
        ));
        let animation_refresh_driver_observer = Rc::new(AnimationRefreshDriverObserver::new(
            embedder_to_constellation_sender.clone(),
        ));

        // When the rendering context exposes its surfman connection and adapter, spawn a
        // dedicated paint thread that owns the WebRender renderer and its own GL context,
        // so that rasterization does not block the UI thread. The paint thread shares no
        // GL objects with the embedder context; frames cross the thread boundary as
        // surfman surfaces (the same mechanism WebGL uses). When the embedder uses a
        // custom rendering context without surfman details, fall back to rendering
        // inline on this thread.
        let paint_thread_startup = match (
            rendering_context.connection(),
            rendering_context.adapter(),
        ) {
            (Some(connection), Some(adapter)) => {
                let inputs = ExternalImageHandlerInputs {
                    id_manager: paint.webrender_external_image_id_manager(),
                    #[cfg(feature = "webgl")]
                    webgl_threads: paint.webgl_threads(),
                    #[cfg(feature = "webgl")]
                    swap_chains: paint.webgl_paint.swap_chains.clone(),
                    #[cfg(feature = "webgl")]
                    busy_webgl_contexts_map: paint.webgl_paint.busy_webgl_contexts_map.clone(),
                    #[cfg(feature = "webgl")]
                    readback_map: paint.webgl_paint.readback_map.clone(),
                    #[cfg(feature = "webgpu")]
                    webgpu_image_map: paint.webgpu_image_map(),
                };
                match PaintThreadHandle::spawn(
                    connection,
                    adapter,
                    rendering_context.size(),
                    painter_id,
                    paint.paint_proxy.clone(),
                    inputs,
                ) {
                    Ok(result) => Some(result),
                    Err(error) => {
                        warn!("Failed to start paint thread, falling back to inline rendering: {error}");
                        None
                    },
                }
            },
            _ => None,
        };

        let webrender_gl = rendering_context.gleam_gl_api();
        let (webrender_renderer, paint_thread, webrender_api_sender) =
            match paint_thread_startup {
                Some((handle, render_api_sender)) => (None, Some(handle), render_api_sender),
                None => {
                    // Inline fallback: create the WebRender renderer on this thread,
                    // rendering directly into the embedder's rendering context.
                    if let Err(err) = rendering_context.make_current() {
                        warn!("Failed to make the rendering context current: {:?}", err);
                    }
                    debug_assert_eq!(webrender_gl.get_error(), gleam::gl::NO_ERROR,);

                    let id_manager = paint.webrender_external_image_id_manager();
                    let mut external_image_handlers =
                        Box::new(WebRenderExternalImageHandlers::new(id_manager));

                    #[cfg(feature = "webgl")]
                    {
                        let image_handler = Box::new(WebGLExternalImages::new(
                            paint.webgl_threads(),
                            rendering_context.clone(),
                            paint.webgl_paint.swap_chains.clone(),
                            paint.webgl_paint.busy_webgl_contexts_map.clone(),
                            paint.webgl_paint.readback_map.clone(),
                        ));
                        external_image_handlers
                            .set_handler(image_handler, WebRenderImageHandlerType::WebGl);
                    }

                    #[cfg(feature = "webgpu")]
                    external_image_handlers.set_handler(
                        Box::new(webgpu::WebGpuExternalImages::new(paint.webgpu_image_map())),
                        WebRenderImageHandlerType::WebGpu,
                    );

                    WindowGLContext::initialize_image_handler(&mut external_image_handlers);

                    rendering_context.prepare_for_rendering();
                    let clear_color = servo_config::pref!(shell_background_color_rgba);
                    let clear_color = ColorF::new(
                        clear_color[0] as f32,
                        clear_color[1] as f32,
                        clear_color[2] as f32,
                        clear_color[3] as f32,
                    );

                    // Use same texture upload method as Gecko with ANGLE:
                    // https://searchfox.org/mozilla-central/source/gfx/webrender_bindings/src/bindings.rs#1215-1219
                    let is_software_webrender =
                        webrender_gl.get_string(RENDERER).starts_with("Software WebRender");
                    let upload_method = if webrender_gl.get_string(RENDERER).starts_with("ANGLE") ||
                        is_software_webrender
                    {
                        UploadMethod::Immediate
                    } else {
                        UploadMethod::PixelBuffer(ONE_TIME_USAGE_HINT)
                    };
                    let worker_threads = std::thread::available_parallelism()
                        .map(|i| i.get())
                        .unwrap_or(pref!(thread_pool_fallback_workers) as usize)
                        .min(pref!(thread_pool_webrender_workers_max).max(1) as usize);
                    let workers = Some(Arc::new(
                        rayon::ThreadPoolBuilder::new()
                            .num_threads(worker_threads)
                            .thread_name(|idx| format!("WRWorker#{}", idx))
                            .start_handler(|_| {
                                servo_base::threadboost::boost_thread(
                                    ThreadPriority::Elevated,
                                    BoostAffinity::Boost,
                                )
                            })
                            .build()
                            .expect("Unable to initialize WebRender worker pool."),
                    ));

                    // sec-spec-comp-1: on-disk shader cache — skips 150-600ms
                    // of runtime GLSL compilation on warm starts. Software
                    // WebRender uses build-time transpiled shaders, so the
                    // cache is skipped there.
                    let cached_programs = if is_software_webrender {
                        None
                    } else {
                        use gleam::gl::{RENDERER as GL_RENDERER, VENDOR as GL_VENDOR, VERSION as GL_VERSION};
                        crate::shader_cache::load_or_create(
                            &webrender_gl.get_string(GL_VENDOR),
                            &webrender_gl.get_string(GL_RENDERER),
                            &webrender_gl.get_string(GL_VERSION),
                        )
                    };
                    let (mut webrender_renderer, webrender_api_sender) =
                        webrender::create_webrender_instance(
                            webrender_gl.clone(),
                            Box::new(RenderNotifier::new(painter_id, paint.paint_proxy.clone())),
                            webrender::WebRenderOptions {
                                // We force the use of optimized shaders here because rendering is broken
                                // on Android emulators with unoptimized shaders. This is due to a known
                                // issue in the emulator's OpenGL emulation layer.
                                // See: https://github.com/servo/servo/issues/31726
                                use_optimized_shaders: true,
            cached_programs,
                                resource_override_path: opts::get().shaders_path.clone(),
                                debug_flags: webrender::DebugFlags::empty(),
                                precache_flags: if pref!(gfx_precache_shaders) {
                                    ShaderPrecacheFlags::FULL_COMPILE
                                } else {
                                    ShaderPrecacheFlags::empty()
                                },
                                enable_aa: pref!(gfx_text_antialiasing_enabled),
                                enable_subpixel_aa: pref!(gfx_subpixel_text_antialiasing_enabled),
                                allow_texture_swizzling: pref!(gfx_texture_swizzling_enabled),
                                // swgl has no runtime shader compilation: only the variants
                                // transpiled at build time exist, and webrender's build strips
                                // DITHERING everywhere — requesting it aborts inside swgl
                                // (unknown shader ps_quad_gradient DITHERING, real-world hit:
                                // youtube.com gradients).
                                enable_dithering: !is_software_webrender,
                                clear_color,
                                // swgl does not implement the depth function this path requires
                                // (verified: assertion in DepthFunc for GL_ALWAYS).
                                clear_caches_with_quads: !is_software_webrender,
                                upload_method,
                                workers,
                                size_of_op: Some(servo_allocator::usable_size),
                                // This ensures that we can use the `PainterId` as the `IdNamespace`, which allows mapping
                                // from `FontKey`, `FontInstanceKey`, and `ImageKey` back to `PainterId`.
                                namespace_alloc_by_client: true,
                                render_backend_hooks: Some(Box::new(BoostWebRenderThread)),
                                scene_builder_hooks: Some(Box::new(BoostWebRenderThread)),
                                shared_font_namespace: Some(painter_id.into()),
                                ..Default::default()
                            },
                            None,
                        )
                        .expect("Unable to initialize WebRender.");

                    webrender_renderer.set_external_image_handler(external_image_handlers);
                    (Some(webrender_renderer), None, webrender_api_sender)
                },
            };

        let webrender_api = webrender_api_sender.create_api_by_client(painter_id.into());
        let webrender_document = webrender_api.add_document(rendering_context.size2d().to_i32());

        let gl_renderer = webrender_gl.get_string(gleam::gl::RENDERER);
        let gl_version = webrender_gl.get_string(gleam::gl::VERSION);
        info!("Running on {gl_renderer} with OpenGL version {gl_version}");

        let painter = Painter {
            painter_id,
            embedder_to_constellation_sender,
            webview_renderers: Default::default(),
            rendering_context,
            needs_repaint: Cell::default(),
            pending_frames: Default::default(),
            screenshot_taker: Default::default(),
            refresh_driver,
            animation_refresh_driver_observer,
            webrender_renderer,
            paint_thread: RefCell::new(paint_thread),
            last_frame_epochs: RefCell::new(FxHashMap::default()),
            paint_thread_requested_generation: Cell::new(0),
            paint_thread_consumed_generation: Cell::new(0),
            parked_frame_texture: RefCell::new(None),
            retiring_frame_textures: RefCell::new(std::collections::VecDeque::new()),
            webrender_api,
            webrender_document,
            webrender_gl,
            last_mouse_move_position: None,
            frame_delayer: Default::default(),
            animation_image_cache: FxHashMap::default(),
            web_content_animator: WebContentAnimator::new(
                paint.event_loop_waker.clone_box(),
                (*timer_refresh_driver).clone(),
            ),
            property_binding_key_counter: Default::default(),
            last_async_render_start: Cell::new(None),
            coalesced_image_updates: paint.paint_proxy.coalesced_image_updates.clone(),
            video_frame_in_flight: Cell::new(VideoFrameInFlight::Idle),
            paint_proxy: paint.paint_proxy.clone(),
            deferred_flush_pending: Cell::new(false),
        };
        if painter.paint_thread.borrow().is_none() {
            painter.assert_gl_framebuffer_complete();
            painter.clear_background();
        }
        painter
    }

    fn generate_property_binding_key<T>(&self) -> PropertyBindingKey<T> {
        let value = self.property_binding_key_counter.get();
        self.property_binding_key_counter
            .update(|counter| counter + 1);
        PropertyBindingKey::<T>::new(value)
    }

    // Slightly below the 16.667 ms VSync period so jitter after a phase-locked
    // VSync tick cannot cause the next VSync frame to be rejected and drop to 30 FPS.
    const MIN_ASYNC_RENDER_INTERVAL: Duration = Duration::from_millis(12);

    pub(crate) fn perform_updates(&mut self) {
        let mut has_deferred_mouse_move = false;
        let mut need_zoom = false;
        let scroll_offset_updates: Vec<_> = self
            .webview_renderers
            .values_mut()
            .filter_map(|webview_renderer| {
                if webview_renderer.flush_ready_pending_mouse_move(&self.webrender_api) {
                    has_deferred_mouse_move = true;
                }
                let (zoom, scroll_result) = webview_renderer
                    .process_pending_scroll_and_pinch_zoom_events(&self.webrender_api);
                need_zoom = need_zoom || (zoom == PinchZoomResult::DidPinchZoom);
                scroll_result
            })
            .collect();

        if has_deferred_mouse_move {
            self.refresh_driver.wake_on_next_frame();
        }

        let dynamic_properties_updated =
            self.web_content_animator.update(&self.webview_renderers) || need_zoom;
        self.maybe_send_scroll_and_dynamic_property_updates_transaction(
            dynamic_properties_updated,
            scroll_offset_updates,
        );
    }

    #[track_caller]
    fn assert_no_gl_error(&self) {
        debug_assert_eq!(self.webrender_gl.get_error(), gleam::gl::NO_ERROR);
    }

    #[track_caller]
    fn assert_gl_framebuffer_complete(&self) {
        debug_assert_eq!(
            (
                self.webrender_gl.get_error(),
                self.webrender_gl
                    .check_frame_buffer_status(gleam::gl::FRAMEBUFFER)
            ),
            (gleam::gl::NO_ERROR, gleam::gl::FRAMEBUFFER_COMPLETE)
        );
    }

    pub(crate) fn webview_renderer(&self, webview_id: WebViewId) -> Option<&WebViewRenderer> {
        self.webview_renderers.get(&webview_id)
    }

    pub(crate) fn webview_renderer_mut(
        &mut self,
        webview_id: WebViewId,
    ) -> Option<&mut WebViewRenderer> {
        self.webview_renderers.get_mut(&webview_id)
    }

    /// Whether or not the renderer is waiting on a frame, either because it has been sent
    /// to WebRender and is not ready yet or because the [`FrameDelayer`] is delaying a frame
    /// waiting for asynchronous (canvas) image updates to complete.
    pub(crate) fn has_pending_frames(&self) -> bool {
        self.pending_frames.get() != 0 || self.frame_delayer.pending_frame
    }

    pub(crate) fn set_needs_repaint(&self, reason: RepaintReason) {
        let mut needs_repaint = self.needs_repaint.get();
        needs_repaint.insert(reason);
        self.needs_repaint.set(needs_repaint);
    }

    pub(crate) fn needs_repaint(&self) -> bool {
        let repaint_reason = self.needs_repaint.get();
        if repaint_reason.is_empty() {
            // Keep frame-start observation alive while observers are
            // registered: a frame start that fires while no repaint is pending
            // otherwise consumes the observation without re-arming it,
            // permanently starving tick-driven animations of frames.
            self.refresh_driver.ensure_observing_if_needed();
            return false;
        }

        // Always allow newly completed paint-thread frames to be consumed immediately.
        if repaint_reason.contains(RepaintReason::PaintThreadFrameReady) {
            return true;
        }

        if self.refresh_driver.wait_to_paint() {
            return false;
        }

        // In async paint-thread mode, pace new RenderAsync launches to the frame interval
        // so rapid invalidations coalesce into one rasterization per display frame.
        if self.paint_thread.borrow().is_some() &&
            servo_config::pref!(gfx_async_paint_composite) &&
            self.last_async_render_start
                .get()
                .is_some_and(|t| t.elapsed() < Self::MIN_ASYNC_RENDER_INTERVAL)
        {
            self.refresh_driver.wake_on_next_frame();
            return false;
        }

        true
    }

    /// Returns true if any animation callbacks (ie `requestAnimationFrame`) are waiting for a response.
    pub(crate) fn animation_callbacks_running(&self) -> bool {
        self.webview_renderers
            .values()
            .any(WebViewRenderer::animation_callbacks_running)
    }

    pub(crate) fn animating_webviews(&self) -> Vec<WebViewId> {
        self.webview_renderers
            .values()
            .filter_map(|webview_renderer| {
                if webview_renderer.animating() {
                    Some(webview_renderer.id)
                } else {
                    None
                }
            })
            .collect()
    }

    pub(crate) fn send_to_constellation(&self, message: EmbedderToConstellationMessage) {
        if let Err(error) = self.embedder_to_constellation_sender.send(message) {
            warn!("Could not send message to constellation ({error:?})");
        }
    }

    #[servo_tracing::instrument(skip_all)]
    pub(crate) fn render(&mut self, time_profiler_channel: &ProfilerChan) {
        if std::env::var("FEATHER_VPROF").is_ok() {
            static RN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = RN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if n % 100 == 1 {
                println!("[vprof] render-call n={} pt={} async={}", n, self.paint_thread.borrow().is_some(), servo_config::pref!(gfx_async_paint_composite));
            }
        }
        let refresh_driver = self.refresh_driver.clone();
        let notified_refresh_driver_observers = refresh_driver.notify_will_paint(self);

        let mut deferred_async_repaint = RepaintReason::empty();
        let is_async_paint_thread =
            self.paint_thread.borrow().is_some() && servo_config::pref!(gfx_async_paint_composite);
        if self.paint_thread.borrow().is_some() {
            if is_async_paint_thread {
                deferred_async_repaint = self.render_on_paint_thread_async();
            } else {
                self.render_on_paint_thread(time_profiler_channel);
            }
        } else {
            if let Err(error) = self.rendering_context.make_current() {
                error!("Cannot render with a non-current context: {error:?}");
                self.set_needs_repaint(RepaintReason::FrameStart);
                return;
            }
            self.assert_no_gl_error();

            self.rendering_context.prepare_for_rendering();

            time_profile!(
                ProfilerCategory::Painting,
                None,
                time_profiler_channel.clone(),
                || {
                    if let Some(renderer) = self.webrender_renderer.as_mut() {
                        renderer.update();
                    }

                    // Paint the scene.
                    // TODO(gw): Take notice of any errors the renderer returns!
                    self.clear_background();
                    if let Some(renderer) = self.webrender_renderer.as_mut() {
                        let size = self.rendering_context.size2d().to_i32();
                        renderer.render(size, 0 /* buffer_age */).ok();
                    }
                }
            );
        }

        // We've painted the default target, which means that from the embedder's perspective,
        // the scene no longer needs to be repainted — unless async render pacing deferred
        // a new paint-thread launch to the next frame tick.
        self.needs_repaint.set(deferred_async_repaint);

        // In sync paint-thread and direct main-thread modes, clear backpressure
        // only once WebRender has published the video frame (`AwaitingRender`)
        // and this synchronous render has consumed it.
        if !is_async_paint_thread &&
            matches!(
                self.video_frame_in_flight.get(),
                VideoFrameInFlight::AwaitingRender(_)
            )
        {
            self.video_frame_in_flight.set(VideoFrameInFlight::Idle);
            self.maybe_flush_coalesced_image_updates();
        }

        if !notified_refresh_driver_observers {
            self.set_needs_repaint(RepaintReason::FrameStart);
        }

        if self.screenshot_taker.has_requests_waiting_on_frame() {
            self.render_synchronously_for_screenshot(time_profiler_channel);
        }
        self.screenshot_taker.maybe_take_screenshots(self);
        self.send_pending_paint_metrics_messages_after_composite();
    }

    /// Render a frame on the paint thread, blocking until it is complete, then
    /// import the resulting surface into the embedder's rendering context and
    /// blit it into the embedder framebuffer. This preserves the exact
    /// externally visible behavior of direct rendering: after this method
    /// returns, the embedder framebuffer contains the latest frame.
    /// Synchronously render a frame through the paint thread and consume it
    /// into the embedder framebuffer, so a screenshot readback in this same
    /// pass observes current content. In async paint-thread compositing the
    /// framebuffer otherwise only receives frames whenever a consumption
    /// happens to land, and a present swap leaves the readable buffer
    /// undefined — readbacks against it capture blank white. Called only when
    /// screenshot requests are pending; the blocking rasterization cost is
    /// acceptable for a user-initiated capture.
    pub(crate) fn render_synchronously_for_screenshot(&self, time_profiler_channel: &ProfilerChan) {
        let has_paint_thread = self.paint_thread.borrow().is_some();
        if !has_paint_thread {
            return;
        }
        let size = self.rendering_context.size2d().to_i32();
        let epoch_pipelines: Vec<_> = self
            .webview_renderers
            .values()
            .flat_map(|webview_renderer| webview_renderer.pipelines.keys().copied())
            .map(Into::into)
            .collect();
        let reply = time_profile!(
            ProfilerCategory::Painting,
            None,
            time_profiler_channel.clone(),
            || {
                self.paint_thread.borrow().as_ref().and_then(|paint_thread| {
                    paint_thread.render(self.webrender_document, size, epoch_pipelines)
                })
            }
        );
        if let Some(reply) = reply {
            *self.last_frame_epochs.borrow_mut() = reply.epochs;
        }
        self.consume_paint_thread_frame();
    }

    fn render_on_paint_thread(&mut self, time_profiler_channel: &ProfilerChan) {
        let size = self.rendering_context.size2d().to_i32();
        let epoch_pipelines: Vec<_> = self
            .webview_renderers
            .values()
            .flat_map(|webview_renderer| webview_renderer.pipelines.keys().copied())
            .map(Into::into)
            .collect();

        let reply = time_profile!(
            ProfilerCategory::Painting,
            None,
            time_profiler_channel.clone(),
            || {
                self.paint_thread.borrow().as_ref().and_then(|paint_thread| {
                    paint_thread.render(self.webrender_document, size, epoch_pipelines)
                })
            }
        );

        if let Some(reply) = reply {
            *self.last_frame_epochs.borrow_mut() = reply.epochs;
        }

        self.consume_paint_thread_frame();
    }

    /// Asynchronous compositing: consume the latest completed paint thread
    /// frame if one is newly available, then kick off a new asynchronous
    /// render if no render is currently in flight and there is new content to
    /// render. Returns immediately in all cases — rasterization never blocks
    /// the calling thread.
    fn render_on_paint_thread_async(&mut self) -> RepaintReason {
        let mut consumed_nothing_new = false;
        let mut consumed_completed_frame = false;
        {
            let paint_thread = self.paint_thread.borrow();
            let Some(paint_thread) = paint_thread.as_ref() else {
                return RepaintReason::empty();
            };

            // Consume a completed frame we have not consumed yet.
            let completed_generation = paint_thread.completed_generation();
            if completed_generation > self.paint_thread_consumed_generation.get() {
                *self.last_frame_epochs.borrow_mut() = paint_thread.completed_epochs();
                self.paint_thread_consumed_generation.set(completed_generation);
                self.consume_paint_thread_frame();
                consumed_completed_frame = true;
            } else {
                consumed_nothing_new = true;
            }
        }
        if consumed_completed_frame {
            let completed_generation = self.paint_thread_consumed_generation.get();
            if let VideoFrameInFlight::AwaitingRender(target) = self.video_frame_in_flight.get() {
                if completed_generation >= target {
                    // The paint-thread frame started after WebRender published our
                    // video update has completed — clear backpressure and flush the
                    // newest coalesced video frame (if any).
                    self.video_frame_in_flight.set(VideoFrameInFlight::Idle);
                    self.maybe_flush_coalesced_image_updates();
                }
            }
        }
        if consumed_nothing_new {
            self.reblit_parked_frame();
        }

        self.kick_off_async_render()
    }

    /// Kick off a new asynchronous paint-thread render if the paint thread is
    /// idle and there is new content. A repaint triggered only by frame
    /// completion (`PaintThreadFrameReady`) consumes the frame but never
    /// starts a new render — otherwise rendering would loop forever. Returns
    /// the content reasons that could not be launched yet and must remain
    /// pending; an empty result means all current content reasons were either
    /// launched or no longer need to be preserved.
    fn kick_off_async_render(&mut self) -> RepaintReason {
        let repaint_reason = self.needs_repaint.get();
        let new_content_reason = repaint_reason.difference(RepaintReason::PaintThreadFrameReady);
        if new_content_reason.is_empty() {
            return RepaintReason::empty();
        }

        let paint_thread = self.paint_thread.borrow();
        let Some(paint_thread) = paint_thread.as_ref() else {
            return RepaintReason::empty();
        };
        if self.paint_thread_requested_generation.get() != paint_thread.completed_generation() {
            return new_content_reason;
        }

        if self
            .last_async_render_start
            .get()
            .is_some_and(|t| t.elapsed() < Self::MIN_ASYNC_RENDER_INTERVAL)
        {
            self.refresh_driver.wake_on_next_frame();
            return new_content_reason;
        }

        let size = self.rendering_context.size2d().to_i32();
        let epoch_pipelines: Vec<_> = self
            .webview_renderers
            .values()
            .flat_map(|webview_renderer| webview_renderer.pipelines.keys().copied())
            .map(Into::into)
            .collect();
        if paint_thread.render_async(self.webrender_document, size, epoch_pipelines) {
            self.paint_thread_requested_generation
                .update(|generation| generation + 1);
            self.last_async_render_start.set(Some(Instant::now()));
        }
        RepaintReason::empty()
    }

    /// Handle the notification that the paint thread finished rasterizing a
    /// frame: request a repaint so that the frame is consumed. This deliberately
    /// uses a dedicated repaint reason that never triggers a new render by
    /// itself.
    pub(crate) fn handle_paint_thread_frame_ready(&self) {
        self.set_needs_repaint(RepaintReason::PaintThreadFrameReady);
    }

    /// Take the front surface of the paint thread's swap chain, import it as a
    /// texture into the embedder's rendering context, blit it into the embedder
    /// framebuffer, and recycle the surface for reuse by the paint thread.
    fn consume_paint_thread_frame(&self) {
        use surfman::chains::SwapChainAPI;

        let paint_thread = self.paint_thread.borrow();
        let Some(paint_thread) = paint_thread.as_ref() else {
            return;
        };
        let swap_chain = paint_thread.swap_chain();
        let Some(surface) = swap_chain.take_surface() else {
            return;
        };

        if let Err(error) = self.rendering_context.make_current() {
            error!("Failed to make the rendering context current: {error:?}");
        }
        let Some((surface_texture, texture_id, texture_size)) =
            self.rendering_context.create_texture(surface)
        else {
            warn!("Failed to import paint thread surface as texture");
            return;
        };
        self.rendering_context
            .blit_texture_to_frame(texture_id, texture_size);
        if std::env::var("FEATHER_VPROF").is_ok() {
            static CB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = CB.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if n % 30 == 1 {
                println!("[vprof] consume-blit n={}", n);
            }
        }

        self.drain_retiring_frame_textures(false);

        // Fence the blit we just issued for the newly parked frame so when the
        // next frame arrives (typically ~16 ms later) the fence is already
        // signaled and we can recycle the previous surface immediately with
        // zero CPU stall while keeping swap-chain depth <= 3 (`buffer_age <= 3`).
        let new_sync = self
            .webrender_gl
            .fence_sync(gleam::gl::SYNC_GPU_COMMANDS_COMPLETE, 0);
        if !new_sync.is_null() {
            self.webrender_gl.flush();
        }
        let previous = self
            .parked_frame_texture
            .borrow_mut()
            .replace((surface_texture, texture_id, texture_size, new_sync));
        if let Some((previous_texture, _, _, previous_sync)) = previous {
            if previous_sync.is_null() {
                if let Some(surface) = self.rendering_context.destroy_texture(previous_texture) {
                    self.webrender_gl.finish();
                    swap_chain.recycle_surface(surface);
                }
            } else {
                let status = self.webrender_gl.client_wait_sync(previous_sync, 0, 0);
                if status == gleam::gl::ALREADY_SIGNALED ||
                    status == gleam::gl::CONDITION_SATISFIED
                {
                    self.webrender_gl.delete_sync(previous_sync);
                    if let Some(surface) = self.rendering_context.destroy_texture(previous_texture)
                    {
                        swap_chain.recycle_surface(surface);
                    }
                } else {
                    let mut retiring = self.retiring_frame_textures.borrow_mut();
                    retiring.push_back((previous_texture, previous_sync));
                    if retiring.len() >= 2 {
                        if let Some((oldest_tex, oldest_sync)) = retiring.pop_front() {
                            drop(retiring);
                            let _ = self.webrender_gl.client_wait_sync(
                                oldest_sync,
                                gleam::gl::SYNC_FLUSH_COMMANDS_BIT,
                                16_000_000,
                            );
                            self.webrender_gl.delete_sync(oldest_sync);
                            if let Some(surface) =
                                self.rendering_context.destroy_texture(oldest_tex)
                            {
                                swap_chain.recycle_surface(surface);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Poll (or wait for, when `wait_all` is true) consumer-side GL fence syncs
    /// on retired paint-thread textures and recycle completed surfaces back into
    /// the swap chain.
    fn drain_retiring_frame_textures(&self, wait_all: bool) {
        use surfman::chains::SwapChainAPI;

        if self.retiring_frame_textures.borrow().is_empty() {
            return;
        }
        if let Err(error) = self.rendering_context.make_current() {
            error!("Failed to make the rendering context current: {error:?}");
        }
        let paint_thread = self.paint_thread.borrow();
        let swap_chain = paint_thread.as_ref().map(|pt| pt.swap_chain());

        loop {
            let entry = {
                let mut retiring = self.retiring_frame_textures.borrow_mut();
                let Some(&(_, sync)) = retiring.front() else {
                    break;
                };
                let status = if wait_all {
                    self.webrender_gl.client_wait_sync(
                        sync,
                        gleam::gl::SYNC_FLUSH_COMMANDS_BIT,
                        100_000_000,
                    )
                } else {
                    self.webrender_gl.client_wait_sync(sync, 0, 0)
                };
                if wait_all ||
                    status == gleam::gl::ALREADY_SIGNALED ||
                    status == gleam::gl::CONDITION_SATISFIED
                {
                    retiring.pop_front()
                } else {
                    break;
                }
            };
            if let Some((texture, sync)) = entry {
                self.webrender_gl.delete_sync(sync);
                if let Some(surface) = self.rendering_context.destroy_texture(texture) {
                    if let Some(ref swap_chain) = swap_chain {
                        swap_chain.recycle_surface(surface);
                    }
                }
            }
        }
    }

    /// Re-blit the most recently consumed paint thread frame into the frame
    /// target. Needed in asynchronous mode for double-buffered embedder
    /// rendering contexts, whose `present` swaps the blitted content away:
    /// without this, the frame target reverts to empty content one present
    /// after each consumed frame.
    fn reblit_parked_frame(&self) {
        self.drain_retiring_frame_textures(false);
        let mut parked = self.parked_frame_texture.borrow_mut();
        let Some(&mut (_, texture_id, texture_size, ref mut sync)) = parked.as_mut() else {
            return;
        };
        if let Err(error) = self.rendering_context.make_current() {
            error!("Failed to make the rendering context current: {error:?}");
        }
        self.rendering_context
            .blit_texture_to_frame(texture_id, texture_size);
        let new_sync = self
            .webrender_gl
            .fence_sync(gleam::gl::SYNC_GPU_COMMANDS_COMPLETE, 0);
        if !new_sync.is_null() {
            if !sync.is_null() {
                self.webrender_gl.delete_sync(*sync);
            }
            *sync = new_sync;
            self.webrender_gl.flush();
        }
    }

    fn clear_background(&self) {
        self.assert_gl_framebuffer_complete();

        // Always clear the entire RenderingContext, regardless of how many WebViews there are
        // or where they are positioned. This is so WebView actually clears even before the
        // first WebView is ready.
        let color = servo_config::pref!(shell_background_color_rgba);
        self.webrender_gl.clear_color(
            color[0] as f32,
            color[1] as f32,
            color[2] as f32,
            color[3] as f32,
        );
        self.webrender_gl.clear(gleam::gl::COLOR_BUFFER_BIT);
    }

    /// Send all pending paint metrics messages after a composite operation, which may advance
    /// the epoch for pipelines in the WebRender scene.
    ///
    /// If there are pending paint metrics, we check if any of the painted epochs is one
    /// of the ones that the paint metrics recorder is expecting. In that case, we get the
    /// current time, inform the constellation about it and remove the pending metric from
    /// the list.
    fn send_pending_paint_metrics_messages_after_composite(&mut self) {
        // From: <https://www.w3.org/TR/paint-timing/#mark-paint-timing>
        // Step 12.2. Set paintTimingInfo’s implementation-defined presentation
        // time to the current high resolution time given document’s relevant
        // global object.
        //
        // Note: As per Servo, this is next in line after `Painter::render`,
        // when the frame is presented to the screen. So we append current time
        // to [`PaintTimingInfo`] and send it to constellation.
        let paint_time = CrossProcessInstant::now();
        let mut paint_metric_events = Vec::new();

        for webview_renderer in self.webview_renderers.values_mut() {
            for (pipeline_id, pipeline) in webview_renderer.pipelines.iter_mut() {
                let current_epoch = if self.paint_thread.borrow().is_some() {
                    self.last_frame_epochs
                        .borrow()
                        .get(&pipeline_id.into())
                        .copied()
                } else {
                    self.webrender_renderer
                        .as_ref()
                        .and_then(|wr| wr.current_epoch(self.webrender_document, pipeline_id.into()))
                };
                let Some(current_epoch) = current_epoch else {
                    continue;
                };

                match pipeline.first_paint_metric {
                    // We need to check whether the current epoch is later, because
                    // CrossProcessPaintMessage::SendInitialTransaction sends an
                    // empty display list to WebRender which can happen before we receive
                    // the first "real" display list.
                    PaintMetricState::Seen(epoch, first_reflow, paint_timing_info)
                        if epoch <= current_epoch =>
                    {
                        assert!(epoch <= current_epoch);
                        #[cfg(feature = "tracing")]
                        tracing::info!(
                            name: "FirstPaint",
                            servo_profiling = true,
                            epoch = ?epoch,
                            paint_time = ?paint_time,
                            pipeline_id = ?pipeline_id,
                        );

                        paint_metric_events.push((
                            *pipeline_id,
                            PaintMetricEvent::FirstPaint(
                                paint_timing_info.with_presentation_time(paint_time),
                                first_reflow,
                            ),
                        ));

                        pipeline.first_paint_metric = PaintMetricState::Sent;
                    },
                    _ => {},
                }

                match pipeline.first_contentful_paint_metric {
                    PaintMetricState::Seen(epoch, first_reflow, paint_timing_info)
                        if epoch <= current_epoch =>
                    {
                        #[cfg(feature = "tracing")]
                        tracing::info!(
                            name: "FirstContentfulPaint",
                            servo_profiling = true,
                            epoch = ?epoch,
                            paint_time = ?paint_time,
                            pipeline_id = ?pipeline_id,
                        );
                        paint_metric_events.push((
                            *pipeline_id,
                            PaintMetricEvent::FirstContentfulPaint(
                                paint_timing_info.with_presentation_time(paint_time),
                                first_reflow,
                            ),
                        ));
                        pipeline.first_contentful_paint_metric = PaintMetricState::Sent;
                    },
                    _ => {},
                }

                let pending_lcp_candidates = &mut pipeline.lcp_candidates;
                while let Some((epoch, (id, area), paint_timing_info)) =
                    pending_lcp_candidates.pop_front()
                {
                    if epoch > current_epoch {
                        pending_lcp_candidates.push_front((epoch, (id, area), paint_timing_info));
                        break;
                    }
                    #[cfg(feature = "tracing")]
                    tracing::info!(
                        name: "LargestContentfulPaint",
                        servo_profiling = true,
                        paint_time = ?paint_time,
                        area = ?area,
                        pipeline_id = ?pipeline_id,
                    );
                    paint_metric_events.push((
                        *pipeline_id,
                        PaintMetricEvent::LargestContentfulPaint(
                            paint_timing_info.with_presentation_time(paint_time),
                            id,
                        ),
                    ));
                }

                let pending_container_timing = &mut pipeline.container_timing_candidates;
                while let Some((epoch, ids)) = pending_container_timing.pop_front() {
                    if epoch > current_epoch {
                        pending_container_timing.push_front((epoch, ids));
                        break;
                    }
                    #[cfg(feature = "tracing")]
                    tracing::info!(
                        name: "ContainerTiming",
                        servo_profiling = true,
                        paint_time = ?paint_time,
                        count = ids.len(),
                        pipeline_id = ?pipeline_id,
                    );
                    paint_metric_events.push((
                        *pipeline_id,
                        PaintMetricEvent::ContainerTiming(paint_time, ids),
                    ));
                }
            }
        }

        for (pipeline_id, event) in paint_metric_events {
            self.send_to_constellation(EmbedderToConstellationMessage::PaintMetric(
                pipeline_id,
                event,
            ));
        }
    }

    /// Queue a new frame in the transaction and increase the pending frames count.
    pub(crate) fn generate_frame(&self, transaction: &mut Transaction, reason: RenderReasons) {
        transaction.generate_frame(0, true /* present */, false /* tracked */, reason);
        self.pending_frames.set(self.pending_frames.get() + 1);
    }

    pub(crate) fn hit_test_at_point_with_api_and_document(
        webrender_api: &RenderApi,
        webrender_document: DocumentId,
        point: DevicePoint,
    ) -> Vec<PaintHitTestResult> {
        // DevicePoint and WorldPoint are the same for us.
        let world_point = WorldPoint::from_untyped(point.to_untyped());
        let results = webrender_api.hit_test(webrender_document, world_point);

        results
            .items
            .iter()
            .map(|item| {
                let pipeline_id = item.pipeline.into();
                let external_scroll_id = ExternalScrollId(item.tag.0, item.pipeline);
                let has_non_passive_wheel_listener =
                    (item.tag.1 & paint_api::HIT_TEST_FLAG_NON_PASSIVE_WHEEL) != 0;
                PaintHitTestResult {
                    pipeline_id,
                    point_in_viewport: Point2D::from_untyped(item.point_in_viewport.to_untyped()),
                    external_scroll_id,
                    has_non_passive_wheel_listener,
                }
            })
            .collect()
    }

    pub(crate) fn send_transaction(&mut self, transaction: Transaction) {
        let _ = self.rendering_context.make_current();
        self.webrender_api
            .send_transaction(self.webrender_document, transaction);
    }

    /// Adds a reset operation that resets all dynamic properties in this WebRender instance,
    /// and then adds all available dynamic properties (with their current values) to the
    /// transaction. This resets the state of all dynamic WebRender properties.
    fn add_dynamic_properties_to_transaction(&self, transaction: &mut Transaction) {
        transaction.reset_dynamic_properties();
        let colors = self.web_content_animator.values(&self.webview_renderers);
        let mut transforms: Vec<_> = self
            .webview_renderers
            .values()
            .filter_map(|webview_renderer| {
                if webview_renderer.hidden() {
                    return None;
                }
                Some(PropertyValue {
                    key: webview_renderer.pinch_zoom_property_binding_key(),
                    value: webview_renderer.root_transform(),
                })
            })
            .collect();
        transforms.extend(
            self.web_content_animator
                .transform_values(&self.webview_renderers),
        );
        transaction.append_dynamic_properties(DynamicProperties {
            transforms,
            floats: Vec::new(),
            colors,
        });
    }

    /// Set the root pipeline for our WebRender scene to a display list that consists of an iframe
    /// for each visible top-level browsing context, applying a transformation on the root for
    /// pinch zoom, page zoom, and HiDPI scaling.
    fn send_root_pipeline_display_list_in_transaction(&self, transaction: &mut Transaction) {
        // Every display list needs a pipeline, but we'd like to choose one that is unlikely
        // to conflict with our content pipelines, which start at (1, 1). (0, 0) is WebRender's
        // dummy pipeline, so we choose (0, 1).
        let root_pipeline = WebRenderPipelineId(0, 1);
        transaction.set_root_pipeline(root_pipeline);

        let mut builder = webrender_api::DisplayListBuilder::new(root_pipeline);
        builder.begin();

        let root_reference_frame = SpatialId::root_reference_frame(root_pipeline);

        let viewport_size = self.rendering_context.size2d().to_f32().to_untyped();
        let viewport_rect = LayoutRect::from_origin_and_size(
            LayoutPoint::zero(),
            LayoutSize::from_untyped(viewport_size),
        );

        let root_clip_id = builder.define_clip_rect(root_reference_frame, viewport_rect);
        let clip_chain_id = builder.define_clip_chain(None, [root_clip_id]);
        for webview_renderer in self.webview_renderers.values() {
            if webview_renderer.hidden() {
                continue;
            }
            let Some(pipeline_id) = webview_renderer.root_pipeline_id else {
                continue;
            };

            let transform = webview_renderer.root_transform();
            let property_binding = PropertyBinding::Binding(
                webview_renderer.pinch_zoom_property_binding_key(),
                transform,
            );

            let webview_reference_frame = builder.push_reference_frame(
                LayoutPoint::zero(),
                root_reference_frame,
                TransformStyle::Flat,
                property_binding,
                ReferenceFrameKind::Transform {
                    is_2d_scale_translation: true,
                    should_snap: true,
                    paired_with_perspective: false,
                },
            );

            let scaled_webview_rect = webview_renderer.rect /
                webview_renderer.device_pixels_per_page_pixel_not_including_pinch_zoom();
            builder.push_iframe(
                LayoutRect::from_untyped(&scaled_webview_rect.to_untyped()),
                LayoutRect::from_untyped(&scaled_webview_rect.to_untyped()),
                &SpaceAndClipInfo {
                    spatial_id: webview_reference_frame,
                    clip_chain_id,
                },
                pipeline_id.into(),
                true,
            );
        }

        let built_display_list = builder.end();

        // NB: We are always passing 0 as the epoch here, but this doesn't seem to
        // be an issue. WebRender will still update the scene and generate a new
        // frame even though the epoch hasn't changed.
        transaction.set_display_list(WebRenderEpoch(0), built_display_list);
        self.update_transaction_with_all_scroll_offsets(transaction);
        self.add_dynamic_properties_to_transaction(transaction);
    }

    /// Set the root pipeline for our WebRender scene to a display list that consists of an iframe
    /// for each visible top-level browsing context, applying a transformation on the root for
    /// pinch zoom, page zoom, and HiDPI scaling.
    fn send_root_pipeline_display_list(&mut self) {
        let mut transaction = Transaction::new();
        self.send_root_pipeline_display_list_in_transaction(&mut transaction);
        self.generate_frame(&mut transaction, RenderReasons::SCENE);
        self.send_transaction(transaction);
    }

    /// Update the given transaction with the scroll offsets of all active scroll nodes in
    /// the WebRender scene. This is necessary because WebRender does not preserve scroll
    /// offsets between scroll tree modifications. If a display list could potentially
    /// modify a scroll tree branch, WebRender needs to have scroll offsets for that
    /// branch.
    ///
    /// TODO(mrobinson): Could we only send offsets for the branch being modified
    /// and not the entire scene?
    fn update_transaction_with_all_scroll_offsets(&self, transaction: &mut Transaction) {
        for webview_renderer in self.webview_renderers.values() {
            for details in webview_renderer.pipelines.values() {
                for node in details.scroll_tree.nodes.iter() {
                    let (Some(offset), Some(external_id)) = (node.offset(), node.external_id())
                    else {
                        continue;
                    };
                    // Skip scroll offsets that are zero, as they are the default.
                    if offset == LayoutVector2D::zero() {
                        continue;
                    }
                    transaction.set_scroll_offsets(
                        external_id,
                        vec![SampledScrollOffset {
                            offset,
                            generation: 0,
                        }],
                    );
                }
            }
        }
    }

    fn maybe_send_scroll_and_dynamic_property_updates_transaction(
        &mut self,
        dynamic_properties_updated: bool,
        scroll_offset_updates: Vec<ScrollResult>,
    ) {
        if scroll_offset_updates.is_empty() && !dynamic_properties_updated {
            return;
        }

        let mut transaction = Transaction::new();
        if dynamic_properties_updated {
            self.add_dynamic_properties_to_transaction(&mut transaction);
        }

        for update in scroll_offset_updates {
            transaction.set_scroll_offsets(
                update.external_scroll_id,
                vec![SampledScrollOffset {
                    offset: update.offset,
                    generation: 0,
                }],
            );
        }

        self.generate_frame(
            &mut transaction,
            RenderReasons::ANIMATED_PROPERTY | RenderReasons::APZ,
        );
        self.send_transaction(transaction);
    }

    pub(crate) fn toggle_webrender_debug(&mut self, option: WebRenderDebugOption) {
        if let Some(paint_thread) = self.paint_thread.borrow().as_ref() {
            paint_thread.toggle_debug_flags(option);
        }
        let Some(renderer) = self.webrender_renderer.as_mut() else {
            if self.paint_thread.borrow().is_some() {
                let mut txn = Transaction::new();
                self.generate_frame(&mut txn, RenderReasons::TESTING);
                self.send_transaction(txn);
            }
            return;
        };
        let mut flags = renderer.get_debug_flags();
        let flag = match option {
            WebRenderDebugOption::Profiler => {
                webrender::DebugFlags::PROFILER_DBG |
                    webrender::DebugFlags::GPU_TIME_QUERIES |
                    webrender::DebugFlags::GPU_SAMPLE_QUERIES
            },
            WebRenderDebugOption::TextureCacheDebug => webrender::DebugFlags::TEXTURE_CACHE_DBG,
            WebRenderDebugOption::RenderTargetDebug => webrender::DebugFlags::RENDER_TARGET_DBG,
        };
        flags.toggle(flag);
        renderer.set_debug_flags(flags);

        let mut txn = Transaction::new();
        self.generate_frame(&mut txn, RenderReasons::TESTING);
        self.send_transaction(txn);
    }

    pub(crate) fn decrement_pending_frames(&self) {
        self.pending_frames.set(self.pending_frames.get() - 1);
    }

    pub(crate) fn report_memory(&self) -> MemoryReport {
        self.webrender_api
            .report_memory(MallocSizeOfOps::new(servo_allocator::usable_size, None))
    }

    /// The backend API report does not include the renderer's allocations.
    pub(crate) fn report_renderer_memory(&self) -> Option<MemoryReport> {
        if let Some(thread) = self.paint_thread.borrow().as_ref() {
            return thread.report_memory();
        }
        // Inline renderer belongs to this thread. Do not pass a fabricated
        // SWGL context; the dependency accepts null to skip that accounting.
        self.webrender_renderer
            .as_ref()
            .map(|renderer| renderer.report_memory(std::ptr::null_mut()))
    }

    pub(crate) fn change_running_animations_state(
        &mut self,
        webview_id: WebViewId,
        pipeline_id: PipelineId,
        animation_state: embedder_traits::AnimationState,
    ) {
        let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) else {
            return;
        };
        if !webview_renderer.change_pipeline_running_animations_state(pipeline_id, animation_state)
        {
            return;
        }
        if !self
            .animation_refresh_driver_observer
            .notify_animation_state_changed(webview_renderer)
        {
            return;
        }

        self.refresh_driver
            .add_observer(self.animation_refresh_driver_observer.clone());
    }

    pub(crate) fn set_frame_tree_for_webview(&mut self, frame_tree: &SendableFrameTree) {
        debug!("{}: Setting frame tree for webview", frame_tree.pipeline.id);

        let webview_id = frame_tree.pipeline.webview_id;
        let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) else {
            warn!(
                "Attempted to set frame tree on unknown WebView (perhaps closed?): {webview_id:?}"
            );
            return;
        };

        webview_renderer.set_frame_tree(frame_tree);
        self.send_root_pipeline_display_list();
    }

    pub(crate) fn set_throttled(
        &mut self,
        webview_id: WebViewId,
        pipeline_id: PipelineId,
        throttled: bool,
    ) {
        let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) else {
            return;
        };
        if !webview_renderer.set_throttled(pipeline_id, throttled) {
            return;
        }

        if self
            .animation_refresh_driver_observer
            .notify_animation_state_changed(webview_renderer)
        {
            self.refresh_driver
                .add_observer(self.animation_refresh_driver_observer.clone());
        }
    }

    pub(crate) fn notify_pipeline_exited(
        &mut self,
        webview_id: WebViewId,
        pipeline_id: PipelineId,
        pipeline_exit_source: PipelineExitSource,
    ) {
        debug!("Paint got pipeline exited: {webview_id:?} {pipeline_id:?}",);
        let retired_clip_masks =
            self.webview_renderers
                .get_mut(&webview_id)
                .and_then(|webview_renderer| {
                    webview_renderer.pipeline_exited(pipeline_id, pipeline_exit_source)
                });

        // Once every part of Servo has finished with this `Pipeline`, drop its
        // retained scene state (built display list, spatial/clip data) from
        // WebRender as well. Without this, `Scene.pipelines` accumulates one
        // entry per navigation for the lifetime of the process.
        if let Some(clip_masks) = retired_clip_masks {
            let mut transaction = Transaction::new();
            transaction.remove_pipeline(pipeline_id.into());
            for key in clip_masks {
                transaction.delete_image(key);
            }
            self.send_transaction(transaction);
        }
    }

    pub(crate) fn send_initial_pipeline_transaction(
        &mut self,
        webview_id: WebViewId,
        pipeline_id: WebRenderPipelineId,
    ) {
        let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) else {
            return warn!("Could not find WebView for incoming display list");
        };

        let starting_epoch = Epoch(0);
        let details = webview_renderer.ensure_pipeline_details(pipeline_id.into());
        details.display_list_epoch = Some(starting_epoch);

        let mut txn = Transaction::new();
        details.replace_clip_masks(&mut txn, Vec::new());
        txn.set_display_list(starting_epoch.into(), (pipeline_id, Default::default()));

        self.generate_frame(&mut txn, RenderReasons::SCENE);
        self.send_transaction(txn);
    }

    pub(crate) fn scroll_node_by_delta(
        &mut self,
        webview_id: WebViewId,
        pipeline_id: WebRenderPipelineId,
        offset: LayoutVector2D,
        external_scroll_id: webrender_api::ExternalScrollId,
    ) {
        let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) else {
            return;
        };

        let pipeline_id = pipeline_id.into();
        let Some(pipeline_details) = webview_renderer.pipelines.get_mut(&pipeline_id) else {
            return;
        };

        let Some(offset) = pipeline_details
            .scroll_tree
            .set_scroll_offset_for_node_with_external_scroll_id(
                external_scroll_id,
                offset,
                ScrollType::Script,
            )
        else {
            // The renderer should be fully up-to-date with script at this point and script
            // should never try to scroll to an invalid location.
            warn!("Could not scroll node with id: {external_scroll_id:?}");
            return;
        };

        let mut transaction = Transaction::new();
        transaction.set_scroll_offsets(
            external_scroll_id,
            vec![SampledScrollOffset {
                offset,
                generation: 0,
            }],
        );

        self.generate_frame(&mut transaction, RenderReasons::APZ);
        self.send_transaction(transaction);
    }

    pub(crate) fn scroll_viewport_by_delta(
        &mut self,
        webview_id: WebViewId,
        delta: LayoutVector2D,
    ) {
        let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) else {
            return;
        };
        let (pinch_zoom_result, scroll_results) = webview_renderer.scroll_viewport_by_delta(delta);
        let did_pinch_zoom = pinch_zoom_result == PinchZoomResult::DidPinchZoom;
        self.maybe_send_scroll_and_dynamic_property_updates_transaction(
            did_pinch_zoom,
            scroll_results,
        );
    }

    pub(crate) fn update_transform_animation(
        &mut self,
        webview_id: WebViewId,
        pipeline_id: servo_base::id::PipelineId,
        key: webrender_api::PropertyBindingKey<LayoutTransform>,
        transform: LayoutTransform,
    ) {
        let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) else {
            return;
        };
        webview_renderer
            .ensure_pipeline_details(pipeline_id)
            .animations
            .update_transform_animation(key, transform);

        let mut transaction = Transaction::new();
        self.add_dynamic_properties_to_transaction(&mut transaction);
        self.generate_frame(&mut transaction, RenderReasons::empty());
        self.send_transaction(transaction);
    }

    pub(crate) fn update_epoch(
        &mut self,
        webview_id: WebViewId,
        pipeline_id: PipelineId,
        epoch: Epoch,
    ) {
        let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) else {
            return warn!("Could not find WebView for Epoch update.");
        };
        // Ordering is safe here: layout sends display lists synchronously
        // within the script-driven reflow, so any list for this epoch is
        // already enqueued ahead of this message. The message is required for
        // epochs whose display list is never retransmitted — content-identical
        // rebuilds dropped by the identity dedup still represent valid frame
        // state for screenshot readiness.
        webview_renderer
            .ensure_pipeline_details(pipeline_id)
            .display_list_epoch = Some(Epoch(epoch.0));
    }

    pub(crate) fn set_wheel_listener_state(
        &mut self,
        webview_id: WebViewId,
        pipeline_id: PipelineId,
        has_document_non_passive_wheel: bool,
        generation: u64,
    ) {
        let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) else {
            return;
        };
        let details = webview_renderer.ensure_pipeline_details(pipeline_id);
        details.has_document_non_passive_wheel = has_document_non_passive_wheel;
        details.expected_wheel_generation = details.expected_wheel_generation.max(generation);
    }

    #[servo_tracing::instrument(skip_all)]
    pub(crate) fn handle_new_display_list(
        &mut self,
        webview_id: WebViewId,
        display_list_descriptor: BuiltDisplayListDescriptor,
        display_list_info_receiver: GenericReceiver<PaintDisplayListInfo>,
        display_list_data_receiver: GenericReceiver<SerializableDisplayListPayload>,
    ) {
        let Ok(display_list_info) = display_list_info_receiver.recv() else {
            return log::error!("Could not receive display list info");
        };
        let Ok(display_list_data) = display_list_data_receiver.recv() else {
            return log::error!("Could not receive display list data");
        };

        let items_data = display_list_data.items_data;
        let spatial_tree = display_list_data.spatial_tree;
        let clip_masks = display_list_data.clip_masks;

        let built_display_list = BuiltDisplayList::from_data(
            DisplayListPayload {
                items_data,
                spatial_tree,
            },
            display_list_descriptor,
        );
        let _span = profile_traits::trace_span!("PaintMessage::SendDisplayList").entered();
        let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) else {
            return warn!("Could not find WebView for incoming display list");
        };

        let old_scale = webview_renderer.device_pixels_per_page_pixel();
        let pipeline_id = display_list_info.pipeline_id;
        let details = webview_renderer.ensure_pipeline_details(pipeline_id.into());

        details.install_new_scroll_tree_and_iframes(
            display_list_info.scroll_tree,
            display_list_info.iframes,
        );
        details.viewport_scale = Some(display_list_info.viewport_details.hidpi_scale_factor);
        details.applied_wheel_generation = details
            .applied_wheel_generation
            .max(display_list_info.wheel_listener_generation);

        let display_list_epoch = display_list_info.epoch;
        let epoch = display_list_info.epoch.into();
        let first_reflow = display_list_info.first_reflow;
        if details.first_paint_metric == PaintMetricState::Waiting &&
            display_list_info
                .paint_timing_report
                .contains(PaintTimingReport::FirstPaint)
        {
            details.first_paint_metric =
                PaintMetricState::Seen(epoch, first_reflow, display_list_info.paint_timing_info);
        }

        if details.first_contentful_paint_metric == PaintMetricState::Waiting &&
            display_list_info
                .paint_timing_report
                .contains(PaintTimingReport::FirstContentfulPaint)
        {
            details.first_contentful_paint_metric =
                PaintMetricState::Seen(epoch, first_reflow, display_list_info.paint_timing_info);
        }

        if let Some(lcp_candidate) = display_list_info.lcp_candidate {
            details.lcp_candidates.push_back((
                epoch,
                lcp_candidate,
                display_list_info.paint_timing_info,
            ));
        }

        let container_timing_candidates = display_list_info.container_timing_candidates;
        if !container_timing_candidates.is_empty() {
            details
                .container_timing_candidates
                .push_back((epoch, container_timing_candidates));
        }

        details.animations.handle_new_display_list(
            display_list_info.caret_property_binding,
            &self.web_content_animator,
        );

        // Churn rate-limiter: continuous mutation pressure (framer-motion-class
        // rAF loops) produces display lists faster than WebRender can rasterize
        // the tiles they invalidate — the mutated regions then never paint at
        // all (the cluely.com blank-below-fold class). Dropping superseded
        // intermediate lists is safe: the mutations that generated them are
        // continuous, so a strictly newer list always follows; when the churn
        // stops, the final list always lands. Never drop the first list — that
        // would break initial paint for pages that mutate exactly once.
        static MIN_INTERVAL_MS: std::sync::LazyLock<u64> = std::sync::LazyLock::new(|| {
            std::env::var("FEATHER_DL_MIN_INTERVAL_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(50)
        });
        if let Some(last) = details.last_display_list_sent {
            let elapsed = last.elapsed();
            if elapsed < std::time::Duration::from_millis(*MIN_INTERVAL_MS) {
                // Defer rather than drop: a burst's *final* list has no strictly
                // newer follow-up (the mutate-exactly-once case — ad creatives
                // written during parse), so dropping it loses content forever.
                // Stash it and arm a one-shot flush timer; newer lists for this
                // pipeline replace the stash, preserving the rate limit under
                // continuous churn while guaranteeing the last list always lands.
                // The replaced stash never uploaded its masks, so dropping
                // it releases the payload without creating orphan GPU keys.
                details.deferred_display_list =
                    Some((epoch, pipeline_id, built_display_list, clip_masks));
                if !self.deferred_flush_pending.replace(true) {
                    let paint_proxy = self.paint_proxy.clone();
                    let delay = std::time::Duration::from_millis(*MIN_INTERVAL_MS) - elapsed;
                    std::thread::spawn(move || {
                        std::thread::sleep(delay);
                        paint_proxy.send(paint_api::PaintMessage::FlushDeferredDisplayLists(
                            webview_id,
                        ));
                    });
                }
                return;
            }
        }
        // This list is outside the rate-limit window and goes out immediately,
        // so it strictly supersedes any stashed older list for this pipeline.
        details.deferred_display_list = None;
        details.last_display_list_sent = Some(std::time::Instant::now());
        // Track the display list epoch on arrival of the list itself, not on
        // the separate epoch-update message: the two travel independently and
        // the message can overtake the list, passing screenshot readiness
        // before the rebuilt content has even reached WebRender.
        details.display_list_epoch = Some(display_list_epoch);

        let mut transaction = Transaction::new();
        details.replace_clip_masks(&mut transaction, clip_masks);
        let is_root_pipeline = Some(pipeline_id.into()) == webview_renderer.root_pipeline_id;
        if is_root_pipeline && old_scale != webview_renderer.device_pixels_per_page_pixel() {
            self.send_root_pipeline_display_list_in_transaction(&mut transaction);
        }

        transaction.set_display_list(epoch, (pipeline_id, built_display_list));

        self.update_transaction_with_all_scroll_offsets(&mut transaction);
        // Generate the frame in the same transaction as the display list:
        // screenshot capture keys on pending-frame drain, and a display list
        // that arrives without a frame leaves a zero-pending window in which
        // capture can fire before any rasterization of the new scene exists
        // (the takeScreenshot-after-mutation reftest race). The flush path
        // already does this; the immediate path mistakenly did not.
        self.generate_frame(&mut transaction, RenderReasons::SCENE);
        self.send_transaction(transaction);
    }

    /// Flush display lists stashed by the churn rate-limiter. Invoked by the
    /// one-shot timer message armed when the first deferral in a burst happens.
    /// Every stashed list is the newest for its pipeline (newer arrivals replace
    /// stashes), so flushing all of them preserves the rate limit while
    /// guaranteeing that a burst's final list always reaches WebRender — the
    /// fix for written-during-parse iframe content never painting.
    pub(crate) fn flush_deferred_display_lists(&mut self, webview_id: WebViewId) {
        self.deferred_flush_pending.set(false);
        let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) else {
            return;
        };

        let mut transaction = Transaction::new();
        let mut submitted_any = false;
        for details in webview_renderer.pipelines.values_mut() {
            if let Some((epoch, pipeline_id, built_display_list, clip_masks)) =
                details.deferred_display_list.take()
            {
                details.last_display_list_sent = Some(std::time::Instant::now());
                // See `handle_new_display_list`: the epoch advances only when
                // the list carrying it actually reaches WebRender.
                details.display_list_epoch = Some(Epoch(epoch.0));
                details.replace_clip_masks(&mut transaction, clip_masks);
                transaction.set_display_list(epoch, (pipeline_id, built_display_list));
                submitted_any = true;
            }
        }
        if !submitted_any {
            return;
        }
        self.update_transaction_with_all_scroll_offsets(&mut transaction);
        self.generate_frame(&mut transaction, RenderReasons::SCENE);
        self.send_transaction(transaction);
    }

    pub(crate) fn generate_frame_for_script(&mut self) {
        self.frame_delayer.set_pending_frame(true);

        if !self.frame_delayer.needs_new_frame() {
            return;
        }

        let mut transaction = Transaction::new();
        self.generate_frame(&mut transaction, RenderReasons::SCENE);
        self.send_transaction(transaction);

        let waiting_pipelines = self.frame_delayer.take_waiting_pipelines();

        self.send_to_constellation(
            EmbedderToConstellationMessage::NoLongerWaitingOnAsynchronousImageUpdates(
                waiting_pipelines,
            ),
        );

        self.frame_delayer.set_pending_frame(false);
        self.screenshot_taker
            .prepare_screenshot_requests_for_render(self)
    }

    fn serializable_image_data_to_image_data_maybe_caching(
        &mut self,
        key: ImageKey,
        data: SerializableImageData,
        is_animated_image: bool,
    ) -> ImageData {
        match data {
            SerializableImageData::Raw(shared_memory) => {
                let data = shared_memory.into_arc_vec();
                if is_animated_image {
                    self.animation_image_cache.insert(key, Arc::clone(&data));
                }
                ImageData::Raw(data)
            },
            SerializableImageData::External(image) => ImageData::External(image),
        }
    }

    /// Flush the newest coalesced epoch-less image updates for this painter into
    /// a single WebRender transaction, gated by `video_frame_in_flight` so at most
    /// one coalesced video frame is ever queued inside WebRender at a time.
    pub(crate) fn maybe_flush_coalesced_image_updates(&mut self) {
        if self.video_frame_in_flight.get() != VideoFrameInFlight::Idle {
            return;
        }
        let drained = self.coalesced_image_updates.drain_ready(self.painter_id);
        if drained.is_empty() {
            return;
        }

        let mut txn = Transaction::new();
        for (key, desc, data) in drained {
            txn.update_image(key, desc, data.into(), &DirtyRect::All);
        }

        // Wait for `NewWebRenderFrameReady` to confirm publication before capturing
        // the target paint-thread generation (avoiding premature backpressure clear
        // from unrelated repaints that started before publication).
        self.generate_frame(&mut txn, RenderReasons::SCENE);
        self.send_transaction(txn);
        self.video_frame_in_flight
            .set(VideoFrameInFlight::AwaitingPublish);

        if std::env::var("FEATHER_PAINTQ_PROF").is_ok() || std::env::var("FEATHER_VPROF").is_ok() {
            static FLUSH_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = FLUSH_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if n % 60 == 1 {
                let stats = self.coalesced_image_updates.stats();
                eprintln!(
                    "[paintq] flush={} enqueued={} replaced={} flushed={} pending_keys={}",
                    n, stats.enqueued, stats.replaced, stats.flushed, stats.pending_keys
                );
            }
        }
    }

    pub(crate) fn update_images(&mut self, updates: SmallVec<[ImageUpdate; 1]>) {
        let mut txn = Transaction::new();
        // Image content updates (video frames in particular) must produce a new
        // frame: the display list is unchanged, so nothing else will ever
        // composite the new texture contents. Without this, video frames decode
        // into WebRender but only become visible when some unrelated event
        // (input, layout damage) happens to generate a frame.
        let mut content_updated = false;
        let mut unblocked_coalesced = false;
        for update in updates {
            match update {
                ImageUpdate::AddImage(key, description, data, is_animated_image) => {
                    txn.add_image(
                        key,
                        description,
                        self.serializable_image_data_to_image_data_maybe_caching(
                            key,
                            data,
                            is_animated_image,
                        ),
                        None,
                    );
                    // An image added after the display list that references it was
                    // already sent must generate a new frame: nothing else ever
                    // composites the new texture contents, so without this the
                    // image only appears when some unrelated event triggers a
                    // frame — a settle race that corrupts captures.
                    content_updated = true;
                    if self
                        .coalesced_image_updates
                        .mark_ordered_update_applied(self.painter_id, key)
                    {
                        unblocked_coalesced = true;
                    }
                },
                ImageUpdate::DeleteImage(key) => {
                    self.coalesced_image_updates
                        .mark_image_deleted(self.painter_id, key);
                    txn.delete_image(key);
                    self.frame_delayer.delete_image(key);
                    self.animation_image_cache.remove(&key);
                },
                ImageUpdate::UpdateImage(key, desc, data, epoch) => {
                    if let Some(epoch) = epoch {
                        self.frame_delayer.update_image(key, epoch);
                        if self
                            .coalesced_image_updates
                            .mark_ordered_update_applied(self.painter_id, key)
                        {
                            unblocked_coalesced = true;
                        }
                    } else {
                        // Epoch-less updates (video frames) are not part of the
                        // canvas delayer's atomic multi-pipeline frame batching,
                        // so they must trigger frame generation themselves.
                        content_updated = true;
                    }
                    let is_animated_image = self.animation_image_cache.contains_key(&key);
                    if is_animated_image && std::env::var("FEATHER_ANIMWIN_DEBUG").is_ok() {
                        eprintln!("ANIMWIN painter update key={key:?} offset={}", desc.offset);
                    }
                    let data = self.serializable_image_data_to_image_data_maybe_caching(
                        key,
                        data,
                        is_animated_image,
                    );
                    txn.update_image(key, desc, data, &DirtyRect::All)
                },
                ImageUpdate::UpdateAnimatedImage(key, desc, data) => {
                    if self
                        .coalesced_image_updates
                        .mark_ordered_update_applied(self.painter_id, key)
                    {
                        unblocked_coalesced = true;
                    }
                    if std::env::var("FEATHER_ANIMWIN_DEBUG").is_ok() {
                        eprintln!(
                            "ANIMWIN painter animated update key={key:?} offset={}",
                            desc.offset
                        );
                    }
                    let data = self.serializable_image_data_to_image_data_maybe_caching(
                        key, data, true,
                    );
                    txn.update_image(key, desc, data, &DirtyRect::All);
                    content_updated = true;
                },
                ImageUpdate::ExternalImageUpdated(_image_key) => {
                    // The external texture object changed in place; there is
                    // no resource-cache transaction to write, but compositing
                    // must still produce a frame that samples it.
                    content_updated = true;
                },
                ImageUpdate::UpdateImageForAnimation(image_key, desc) => {
                    if self
                        .coalesced_image_updates
                        .mark_ordered_update_applied(self.painter_id, image_key)
                    {
                        unblocked_coalesced = true;
                    }
                    let Some(image) = self.animation_image_cache.get(&image_key) else {
                        error!("Could not find image key in image cache.");
                        continue;
                    };
                    txn.update_image(
                        image_key,
                        desc,
                        ImageData::new_shared(image.clone()),
                        &DirtyRect::All,
                    );
                    content_updated = true;
                },
            }
        }

        if self.frame_delayer.needs_new_frame() {
            self.frame_delayer.set_pending_frame(false);
            self.generate_frame(&mut txn, RenderReasons::SCENE);
            let waiting_pipelines = self.frame_delayer.take_waiting_pipelines();

            self.send_to_constellation(
                EmbedderToConstellationMessage::NoLongerWaitingOnAsynchronousImageUpdates(
                    waiting_pipelines,
                ),
            );

            self.screenshot_taker
                .prepare_screenshot_requests_for_render(&*self);
        } else if content_updated {
            // Video frame content updates change what the scene must show but
            // do not themselves create any repaint reason — and
            // PaintThreadFrameReady alone deliberately never kicks a new
            // render. Without this the rasterize/composite chain deadlocks in
            // steady state: frames generate but never rasterize, no
            // frame-ready notification fires, and the screen freezes at the
            // first frame until some unrelated input creates a repaint.
            self.set_needs_repaint(RepaintReason::NewWebRenderFrame);
            if std::env::var("FEATHER_VPROF").is_ok() {
                static G: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let g = G.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                if g % 30 == 1 {
                    eprintln!("[vprof] genframe g={}", g);
                }
            }
            self.generate_frame(&mut txn, RenderReasons::SCENE);
        }

        self.send_transaction(txn);

        if unblocked_coalesced {
            self.maybe_flush_coalesced_image_updates();
        }
    }

    pub(crate) fn delay_new_frames_for_canvas(
        &mut self,
        pipeline_id: PipelineId,
        canvas_epoch: Epoch,
        image_keys: Vec<ImageKey>,
    ) {
        self.frame_delayer
            .add_delay(pipeline_id, canvas_epoch, image_keys);
    }

    pub(crate) fn add_font(
        &mut self,
        font_key: FontKey,
        data: Arc<GenericSharedMemory>,
        index: u32,
    ) {
        // In single process mode, this avoids a copy, as it only clones the
        // GenericSharedMemory which has cheap clones.
        let data = Arc::unwrap_or_clone(data).into_arc_vec();
        let mut transaction = Transaction::new();
        transaction.update_resources(vec![ResourceUpdate::AddFont(webrender::AddFont::Raw(
            font_key, data, index,
        ))]);
        self.send_transaction(transaction);
    }

    pub(crate) fn add_system_font(&mut self, font_key: FontKey, native_handle: NativeFontHandle) {
        let mut transaction = Transaction::new();
        transaction.add_native_font(font_key, native_handle);
        self.send_transaction(transaction);
    }

    pub(crate) fn add_font_instance(
        &mut self,
        instance_key: FontInstanceKey,
        font_key: FontKey,
        size: f32,
        flags: FontInstanceFlags,
        platform_options: FontInstancePlatformOptions,
        variations: Vec<FontVariation>,
    ) {
        let variations = if pref!(layout_css_font_variations_enabled) {
            variations
        } else {
            vec![]
        };

        let mut transaction = Transaction::new();

        let font_instance_options = FontInstanceOptions {
            flags,
            ..Default::default()
        };
        transaction.add_font_instance(
            instance_key,
            font_key,
            size,
            Some(font_instance_options),
            Some(platform_options),
            variations,
        );

        self.send_transaction(transaction);
    }

    pub(crate) fn remove_fonts(&mut self, keys: Vec<FontKey>, instance_keys: Vec<FontInstanceKey>) {
        let mut transaction = Transaction::new();

        for instance in instance_keys.into_iter() {
            transaction.delete_font_instance(instance);
        }
        for key in keys.into_iter() {
            transaction.delete_font(key);
        }

        self.send_transaction(transaction);
    }

    pub(crate) fn set_viewport_description(
        &mut self,
        webview_id: WebViewId,
        viewport_description: ViewportDescription,
    ) {
        if let Some(webview) = self.webview_renderers.get_mut(&webview_id) {
            webview.set_viewport_description(viewport_description);
        }
    }

    pub(crate) fn handle_screenshot_readiness_reply(
        &self,
        webview_id: WebViewId,
        expected_epochs: FxHashMap<PipelineId, Epoch>,
        readiness: ScreenshotReadiness,
    ) {
        self.screenshot_taker.handle_screenshot_readiness_reply(
            webview_id,
            expected_epochs,
            readiness,
            self,
        );
    }

    pub(crate) fn add_webview(
        &mut self,
        webview: Box<dyn WebViewTrait>,
        viewport_details: ViewportDetails,
    ) {
        let property_binding_key = self.generate_property_binding_key();
        self.webview_renderers
            .entry(webview.id())
            .or_insert(WebViewRenderer::new(
                webview,
                viewport_details,
                self.embedder_to_constellation_sender.clone(),
                self.refresh_driver.clone(),
                self.webrender_document,
                property_binding_key,
            ));
    }

    pub(crate) fn remove_webview(&mut self, webview_id: WebViewId) {
        let Some(webview_renderer) = self.webview_renderers.remove(&webview_id) else {
            warn!("Tried removing unknown WebView: {webview_id:?}");
            return;
        };

        let mut transaction = Transaction::new();
        for (pipeline_id, details) in &webview_renderer.pipelines {
            transaction.remove_pipeline(pipeline_id.into());
            for key in &details.submitted_clip_mask_keys {
                transaction.delete_image(*key);
            }
        }
        self.send_transaction(transaction);

        self.send_root_pipeline_display_list();
    }

    pub(crate) fn is_empty(&mut self) -> bool {
        self.webview_renderers.is_empty()
    }

    pub(crate) fn set_webview_hidden(
        &mut self,
        webview_id: WebViewId,
        hidden: bool,
    ) -> Result<(), UnknownWebView> {
        debug!("Setting WebView visiblity for {webview_id:?} to hidden={hidden}");
        let Some(webview_renderer) = self.webview_renderer_mut(webview_id) else {
            return Err(UnknownWebView(webview_id));
        };
        if !webview_renderer.set_hidden(hidden) {
            return Ok(());
        }
        self.send_root_pipeline_display_list();
        Ok(())
    }

    pub(crate) fn set_hidpi_scale_factor(
        &mut self,
        webview_id: WebViewId,
        new_scale_factor: Scale<f32, DeviceIndependentPixel, DevicePixel>,
    ) {
        let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) else {
            return;
        };
        if !webview_renderer.set_hidpi_scale_factor(new_scale_factor) {
            return;
        }
        webview_renderer.webview.notify_viewport_updated();

        self.send_root_pipeline_display_list();
        self.set_needs_repaint(RepaintReason::Resize);
    }

    pub(crate) fn set_screen_size(
        &mut self,
        webview_id: WebViewId,
        new_size: Size2D<f32, DevicePixel>,
    ) {
        let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) else {
            return;
        };
        webview_renderer.set_screen_size(new_size);
    }

    pub(crate) fn resize_rendering_context(&mut self, new_size: PhysicalSize<u32>) {
        if self.rendering_context.size() == new_size {
            return;
        }

        if let Err(error) = self.rendering_context.make_current() {
            error!("Cannot resize rendering context: {error:?}; skipping GL operations");
            return;
        }
        self.rendering_context.resize(new_size);
        if let Some(paint_thread) = self.paint_thread.borrow().as_ref() {
            paint_thread.resize(new_size);
        }

        let new_size = Size2D::new(new_size.width as f32, new_size.height as f32);
        let new_viewport_rect = Rect::from(new_size).to_box2d();
        for webview_renderer in self.webview_renderers.values_mut() {
            webview_renderer.set_rect(new_viewport_rect);
            webview_renderer.webview.notify_viewport_updated();
        }

        let mut transaction = Transaction::new();
        transaction.set_document_view(new_viewport_rect.to_i32());
        self.send_transaction(transaction);

        self.send_root_pipeline_display_list();
        self.set_needs_repaint(RepaintReason::Resize);
    }

    pub(crate) fn set_page_zoom(&mut self, webview_id: WebViewId, new_zoom: f32) {
        if let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) &&
            webview_renderer.set_page_zoom(Scale::new(new_zoom))
        {
            webview_renderer.webview.notify_viewport_updated();
        }
    }

    pub(crate) fn page_zoom(&self, webview_id: WebViewId) -> f32 {
        self.webview_renderers
            .get(&webview_id)
            .map(|webview_renderer| webview_renderer.page_zoom.get())
            .unwrap_or(1.)
    }

    /// Returns whether the event was sent onward and, if the webview is
    /// known, the ids of any coalesced mouse moves overwritten and dropped by
    /// this event — callers must report those ids as handled since they will
    /// never be dispatched.
    pub(crate) fn notify_input_event(
        &mut self,
        webview_id: WebViewId,
        event: InputEventAndId,
        overwritten_ids: &mut Vec<InputEventId>,
    ) -> bool {
        self.webview_renderers
            .get_mut(&webview_id)
            .is_some_and(|webview_renderer| {
                match &event.event {
                    InputEvent::MouseMove(event) => {
                        // We only track the last mouse move position for non-touch events.
                        if !event.is_compatibility_event_for_touch {
                            let event_point = event
                                .point
                                .as_device_point(webview_renderer.device_pixels_per_page_pixel());
                            self.last_mouse_move_position = Some(event_point);
                        }
                    },
                    InputEvent::MouseLeftViewport(_) => {
                        self.last_mouse_move_position = None;
                    },
                    _ => {},
                }

                let (sent, overwritten_move_id) = webview_renderer.notify_input_event(
                    &self.webrender_api,
                    &self.needs_repaint,
                    event,
                );
                if webview_renderer.has_pending_mouse_move() {
                    self.refresh_driver.wake_on_next_frame();
                }
                overwritten_ids.extend(overwritten_move_id);
                sent
            })
    }

    pub(crate) fn horizontal_wheel_input_state(
        &self,
        webview_id: WebViewId,
        point: WebViewPoint,
    ) -> Option<HorizontalWheelInputState> {
        self.webview_renderers
            .get(&webview_id)?
            .horizontal_wheel_input_state(&self.webrender_api, point)
    }

    pub(crate) fn notify_scroll_event(
        &mut self,
        webview_id: WebViewId,
        scroll: Scroll,
        point: WebViewPoint,
    ) {
        if let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) {
            webview_renderer.notify_scroll_event(scroll, point);
        }
    }

    pub(crate) fn adjust_pinch_zoom(
        &mut self,
        webview_id: WebViewId,
        pinch_zoom_delta: f32,
        center: DevicePoint,
    ) {
        if let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) {
            webview_renderer.adjust_pinch_zoom(pinch_zoom_delta, center);
        }
    }

    pub(crate) fn pinch_zoom(&self, webview_id: WebViewId) -> f32 {
        self.webview_renderers
            .get(&webview_id)
            .map(|webview_renderer| webview_renderer.pinch_zoom().zoom_factor().0)
            .unwrap_or(1.)
    }

    pub(crate) fn device_pixels_per_page_pixel(
        &self,
        webview_id: WebViewId,
    ) -> Scale<f32, CSSPixel, DevicePixel> {
        self.webview_renderers
            .get(&webview_id)
            .map(WebViewRenderer::device_pixels_per_page_pixel)
            .unwrap_or_default()
    }

    pub(crate) fn request_screenshot(
        &self,
        webview_id: WebViewId,
        rect: Option<WebViewRect>,
        readiness: ScreenshotReadiness,
        callback: Box<dyn FnOnce(Result<RgbaImage, ScreenshotCaptureError>) + 'static>,
    ) {
        let Some(webview) = self.webview_renderers.get(&webview_id) else {
            return;
        };

        let rect = rect.map(|rect| rect.as_device_rect(webview.device_pixels_per_page_pixel()));
        self.screenshot_taker
            .request_screenshot(webview_id, rect, readiness, callback);
        self.send_to_constellation(EmbedderToConstellationMessage::RequestScreenshotReadiness(
            webview_id, readiness,
        ));
    }

    pub(crate) fn notify_input_event_handled(
        &mut self,
        webview_id: WebViewId,
        input_event_id: InputEventId,
        result: InputEventResult,
    ) {
        let Some(webview_renderer) = self.webview_renderers.get_mut(&webview_id) else {
            warn!("Handled input event for unknown webview: {webview_id}");
            return;
        };
        webview_renderer.notify_input_event_handled(&self.needs_repaint, input_event_id, result);
    }

    pub(crate) fn refresh_cursor(&self) {
        let Some(last_mouse_move_position) = self.last_mouse_move_position else {
            return;
        };

        let Some(hit_test_result) = Self::hit_test_at_point_with_api_and_document(
            &self.webrender_api,
            self.webrender_document,
            last_mouse_move_position,
        )
        .first()
        .cloned() else {
            return;
        };

        if let Err(error) = self.embedder_to_constellation_sender.send(
            EmbedderToConstellationMessage::RefreshCursor(hit_test_result.pipeline_id),
        ) {
            warn!("Sending event to constellation failed ({:?}).", error);
        }
    }

    pub(crate) fn handle_new_webrender_frame_ready(&mut self, repaint_needed: bool) {
        if repaint_needed {
            self.refresh_cursor()
        }

        if repaint_needed || self.animation_callbacks_running() {
            self.set_needs_repaint(RepaintReason::NewWebRenderFrame);
        }

        if self.video_frame_in_flight.get() == VideoFrameInFlight::AwaitingPublish &&
            self.pending_frames.get() == 0
        {
            if repaint_needed {
                let target_gen = if self.paint_thread.borrow().is_some() {
                    self.paint_thread_requested_generation.get() + 1
                } else {
                    0
                };
                self.video_frame_in_flight
                    .set(VideoFrameInFlight::AwaitingRender(target_gen));
            } else {
                // No-op frame needs no render; release backpressure and immediately
                // flush any coalesced update that arrived while awaiting publish.
                self.video_frame_in_flight.set(VideoFrameInFlight::Idle);
                self.maybe_flush_coalesced_image_updates();
            }
        }

        // WebRender has now published the scene, so it is safe to start async
        // rasterization without waiting for an embedder paint. Launching any
        // earlier races the resource/scene transaction; launching only from
        // embedder paint causes a redundant present of the parked frame first.
        if self.paint_thread.borrow().is_some() && servo_config::pref!(gfx_async_paint_composite) {
            let deferred = self.kick_off_async_render();
            let frame_ready = self.needs_repaint.get() & RepaintReason::PaintThreadFrameReady;
            self.needs_repaint.set(deferred | frame_ready);
        }

        // If we received a new frame and a repaint isn't necessary, it may be that this
        // is the last frame that was pending. In that case, trigger a manual repaint so
        // that the screenshot can be taken at the end of the repaint procedure.
        if !repaint_needed {
            self.screenshot_taker
                .maybe_trigger_paint_for_screenshot(self);
        }
    }

    pub(crate) fn webviews_needing_repaint(&self) -> Vec<WebViewId> {
        // In async paint-thread mode, content invalidations mean that
        // rasterization should start, not that a consumable frame exists yet.
        // Notifying then makes the embedder re-blit and present the parked
        // previous frame, followed by a second present when rasterization
        // completes. Only expose the frame-ready transition in that mode.
        let ready_for_embedder = if self.paint_thread.borrow().is_some() &&
            servo_config::pref!(gfx_async_paint_composite)
        {
            self.needs_repaint
                .get()
                .contains(RepaintReason::PaintThreadFrameReady)
        } else {
            self.needs_repaint()
        };
        if ready_for_embedder {
            self.webview_renderers
                .values()
                .map(|webview_renderer| webview_renderer.id)
                .collect()
        } else {
            Vec::new()
        }
    }

    pub(crate) fn scroll_trees_memory_usage(
        &self,
        ops: &mut malloc_size_of::MallocSizeOfOps,
    ) -> usize {
        self.webview_renderers
            .values()
            .map(|renderer| renderer.scroll_trees_memory_usage(ops))
            .sum::<usize>()
    }
}

/// A struct that is reponsible for delaying frame requests until all new canvas images
/// for a particular "update the rendering" call in the `ScriptThread` have been
/// sent to WebRender.
///
/// These images may be updated in WebRender asynchronously in the canvas task. A frame
/// is then requested if:
///
///  - The renderer has received a GenerateFrame message from a `ScriptThread`.
///  - All pending image updates have finished and have been noted in the [`FrameDelayer`].
#[derive(Default)]
pub(crate) struct FrameDelayer {
    /// The latest [`Epoch`] of canvas images that have been sent to WebRender. Note
    /// that this only records the `Epoch`s for canvases and only ones that are involved
    /// in "update the rendering".
    image_epochs: FxHashMap<ImageKey, Epoch>,
    /// A map of all pending canvas images
    pending_canvas_images: FxHashMap<ImageKey, Epoch>,
    /// Whether or not we have a pending frame.
    pub(crate) pending_frame: bool,
    /// A list of pipelines that should be notified when we are no longer waiting for
    /// canvas images.
    waiting_pipelines: FxHashSet<PipelineId>,
}

impl FrameDelayer {
    pub(crate) fn delete_image(&mut self, image_key: ImageKey) {
        self.image_epochs.remove(&image_key);
        self.pending_canvas_images.remove(&image_key);
    }

    pub(crate) fn update_image(&mut self, image_key: ImageKey, epoch: Epoch) {
        self.image_epochs.insert(image_key, epoch);
        let Entry::Occupied(entry) = self.pending_canvas_images.entry(image_key) else {
            return;
        };
        if *entry.get() <= epoch {
            entry.remove();
        }
    }

    pub(crate) fn add_delay(
        &mut self,
        pipeline_id: PipelineId,
        canvas_epoch: Epoch,
        image_keys: Vec<ImageKey>,
    ) {
        for image_key in image_keys.into_iter() {
            // If we've already seen the necessary epoch for this image, do not
            // start waiting for it.
            if self
                .image_epochs
                .get(&image_key)
                .is_some_and(|epoch_seen| *epoch_seen >= canvas_epoch)
            {
                continue;
            }
            self.pending_canvas_images.insert(image_key, canvas_epoch);
        }
        self.waiting_pipelines.insert(pipeline_id);
    }

    pub(crate) fn needs_new_frame(&self) -> bool {
        self.pending_frame && self.pending_canvas_images.is_empty()
    }

    pub(crate) fn set_pending_frame(&mut self, value: bool) {
        self.pending_frame = value;
    }

    pub(crate) fn take_waiting_pipelines(&mut self) -> Vec<PipelineId> {
        self.waiting_pipelines.drain().collect()
    }
}

/// The paint status of a particular pipeline in a [`Painter`]. This is used to trigger metrics
/// in script (via the constellation) when display lists are received.
///
/// See <https://w3c.github.io/paint-timing/#first-contentful-paint>.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum PaintMetricState {
    /// The painter is still waiting to process a display list which triggers this metric.
    Waiting,
    /// The painter has processed the display list which will trigger this event, marked the Servo
    /// instance ready to paint, and is waiting for the given epoch to actually be rendered.
    /// Carries the paint timing info of the display list that triggered this metric.
    Seen(
        WebRenderEpoch,
        bool, /* first_reflow */
        PaintTimingInfo,
    ),
    /// The metric has been sent to the constellation and no more work needs to be done.
    Sent,
}

/// Hook implementation to boost webrender thread priority.
struct BoostWebRenderThread;

impl RenderBackendHooks for BoostWebRenderThread {
    fn init_thread(&self) {
        servo_base::threadboost::boost_thread(ThreadPriority::Elevated, BoostAffinity::Boost);
    }
}

impl SceneBuilderHooks for BoostWebRenderThread {
    fn register(&self) {
        servo_base::threadboost::boost_thread(ThreadPriority::Elevated, BoostAffinity::Boost);
    }

    fn pre_scene_build(&self) {}

    fn pre_scene_swap(&self) {}

    fn post_scene_swap(
        &self,
        _document_id: &Vec<DocumentId>,
        _info: webrender::PipelineInfo,
        _schedule_frame: bool,
    ) {
    }

    fn post_resource_update(&self, _document_ids: &Vec<DocumentId>) {}

    fn post_empty_scene_build(&self) {}

    fn poke(&self) {}

    fn deregister(&self) {}
}
