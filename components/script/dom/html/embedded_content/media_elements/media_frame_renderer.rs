/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::sync::{Arc, Mutex, RwLock, Weak};

use euclid::default::Size2D;
use layout_api::MediaFrame;
use media::{GLPlayerMsg, GLPlayerMsgForward, WindowGLContext};
use paint_api::{CrossProcessPaintApi, ImageUpdate, SerializableImageData};
use pixels::RasterImage;
use servo_base::generic_channel::{GenericCallback, GenericSharedMemory};
use servo_base::id::WebViewId;
use servo_media::player::video::{VideoColorRange, VideoColorSpace, VideoFrame, VideoFrameRenderer};
use webrender_api::{
    ColorRange, ExternalImageData, ExternalImageId, ExternalImageType, ImageBufferKind,
    ImageDescriptor, ImageDescriptorFlags, ImageFormat, ImageKey, YuvColorSpace,
};


struct GLPlayerWork {
    message: GLPlayerMsgForward,
    weak_video_renderer: Weak<Mutex<MediaFrameRenderer>>,
    glplayer_id: Arc<RwLock<Option<u64>>>,
}

fn glplayer_worker_sender() -> crossbeam_channel::Sender<GLPlayerWork> {
    static SENDER: std::sync::OnceLock<crossbeam_channel::Sender<GLPlayerWork>> =
        std::sync::OnceLock::new();
    SENDER
        .get_or_init(|| {
            let (sender, receiver) = crossbeam_channel::unbounded::<GLPlayerWork>();
            std::thread::Builder::new()
                .name("GLPlayerHandler".to_owned())
                .spawn(move || {
                    while let Ok(work) = receiver.recv() {
                        handle_glplayer_work(work);
                    }
                })
                .expect("Could not create GL player handler thread");
            sender
        })
        .clone()
}

fn handle_glplayer_work(work: GLPlayerWork) {
    trace!("GLPlayer message {:?}", work.message);

    // A missing renderer/frame must still answer Lock: WebRender blocks in
    // its external-image callback until a response arrives. Texture zero is
    // the default texture and composites as empty/black; dropping the reply
    // can instead deadlock the paint pipeline during element teardown.
    let video_renderer = work.weak_video_renderer.upgrade();
    match work.message {
        GLPlayerMsgForward::Lock(sender) => {
            let response = video_renderer.and_then(|video_renderer| {
                video_renderer
                    .lock()
                    .unwrap()
                    .current_frame_holder
                    .as_mut()
                    .map(|holder| {
                        holder.lock();
                        holder.get()
                    })
            });
            sender
                .send(response.unwrap_or((0, Size2D::new(0, 0), 0)))
                .unwrap();
        },
        GLPlayerMsgForward::Unlock() => {
            if let Some(video_renderer) = video_renderer {
                if let Some(holder) = video_renderer
                    .lock()
                    .unwrap()
                    .current_frame_holder
                    .as_mut()
                {
                    holder.unlock()
                }
            }
        },
        GLPlayerMsgForward::PlayerId(id) => {
            let mut glplayer_id = work.glplayer_id.write().unwrap();
            if let Some(already_set_id) = *glplayer_id {
                error!("Player id already set to {already_set_id} will be replaced with {id}");
            }
            *glplayer_id = Some(id);
        },
    }
}

#[derive(MallocSizeOf, PartialEq)]
enum FrameStatus {
    Locked,
    Unlocked,
}

#[derive(MallocSizeOf)]
pub(crate) struct FrameHolder {
    status: FrameStatus,
    frame: VideoFrame,
    /// Recently replaced frames, held back from being dropped.
    ///
    /// WebRender's unlock only means the GL commands sampling the texture
    /// have been *issued*, not that they have completed — GL execution is
    /// asynchronous. Dropping a frame releases its gstreamer buffer back to
    /// the decoder pool, whose memory then gets overwritten by new decode
    /// output while the GPU pipeline may still sample it as a texture —
    /// measured as horizontal-stripe/chroma corruption once compositing
    /// moved off the UI thread (previously masked by the synchronous
    /// render's implicit pipeline drain). Until fence-based synchronization
    /// lands, retire frames through a short delay queue so the GL pipeline
    /// has drained by the time the buffer returns to the pool.
    retired: std::collections::VecDeque<VideoFrame>,
}

/// How many replaced frames are kept alive before the oldest is dropped.
/// At 30fps this holds buffers back ~100ms — comfortably beyond any GL
/// pipeline drain lag — at the cost of a few MB per playing video.
const RETIRED_FRAMES_KEPT: usize = 4;

impl FrameHolder {
    fn new(frame: VideoFrame) -> FrameHolder {
        FrameHolder {
            status: FrameStatus::Unlocked,
            frame,
            retired: std::collections::VecDeque::new(),
        }
    }

    fn lock(&mut self) {
        if self.status == FrameStatus::Unlocked {
            self.status = FrameStatus::Locked;
        };
    }

    fn unlock(&mut self) {
        if self.status == FrameStatus::Locked {
            self.status = FrameStatus::Unlocked;
        };
    }

    fn set(&mut self, new_frame: VideoFrame) {
        if self.status == FrameStatus::Unlocked {
            let old = std::mem::replace(&mut self.frame, new_frame);
            self.retired.push_back(old);
            if self.retired.len() > RETIRED_FRAMES_KEPT {
                self.retired.pop_front();
            }
        };
    }

    fn get(&self) -> (u32, Size2D<i32>, usize) {
        if self.status == FrameStatus::Locked {
            (
                self.frame.get_texture_id(),
                Size2D::new(self.frame.get_width(), self.frame.get_height()),
                0,
            )
        } else {
            unreachable!();
        }
    }

    pub(crate) fn get_frame(&self) -> VideoFrame {
        self.frame.clone()
    }
}

#[derive(MallocSizeOf)]
pub(crate) struct MediaFrameRenderer {
    webview_id: WebViewId,
    player_id: Option<usize>,
    #[conditional_malloc_size_of]
    glplayer_id: Arc<RwLock<Option<u64>>>,
    paint_api: CrossProcessPaintApi,
    player_context: WindowGLContext,
    current_frame: Option<MediaFrame>,
    old_frame: Option<MediaFrame>,
    very_old_frame: Option<MediaFrame>,
    current_frame_holder: Option<FrameHolder>,
    /// <https://html.spec.whatwg.org/multipage/#poster-frame>
    poster_frame: Option<MediaFrame>,
}

impl MediaFrameRenderer {
    pub(crate) fn new(
        webview_id: WebViewId,
        paint_api: CrossProcessPaintApi,
        player_context: WindowGLContext,
    ) -> Self {
        Self {
            webview_id,
            player_id: None,
            glplayer_id: Arc::new(RwLock::new(None)),
            paint_api,
            player_context,
            current_frame: None,
            old_frame: None,
            very_old_frame: None,
            current_frame_holder: None,
            poster_frame: None,
        }
    }

    pub(crate) fn current_frame(&self) -> Option<MediaFrame> {
        self.current_frame
    }

    pub(crate) fn poster_frame(&self) -> Option<MediaFrame> {
        self.poster_frame
    }

    pub(crate) fn current_frame_holder(&self) -> Option<&FrameHolder> {
        self.current_frame_holder.as_ref()
    }

    pub(crate) fn setup(
        &mut self,
        player_id: usize,
        weak_video_renderer: Weak<Mutex<MediaFrameRenderer>>,
    ) {
        self.player_id = Some(player_id);
        let glplayer_id = self.glplayer_id.clone();
        let callback = GenericCallback::new(move |message| {
            let message = message.unwrap();

            // WebRender blocks in its external-image lock callback until the
            // reply arrives, but the GenericCallback itself may run on the
            // process-wide router thread. Do the frame-holder work on a small
            // dedicated worker: neither the script thread nor the router is
            // allowed to gate compositing, while this channel preserves the
            // GL player's lock/unlock ordering.
            if glplayer_worker_sender()
                .send(GLPlayerWork {
                    message,
                    weak_video_renderer: weak_video_renderer.clone(),
                    glplayer_id: glplayer_id.clone(),
                })
                .is_err()
            {
                warn!("Could not service GL player message");
            }
        })
        .expect("Could not create callback");

        if let Some(glplayer_thread_sender) = &self.player_context.glplayer_thread_sender {
            glplayer_thread_sender
                .send(GLPlayerMsg::RegisterPlayer(callback))
                .unwrap();
        }
    }

    pub(crate) fn reset(&mut self) {
        self.player_id = None;

        if let Some(glplayer_id) = self.glplayer_id.write().unwrap().take() {
            self.player_context
                .send(GLPlayerMsg::UnregisterPlayer(glplayer_id));
        }

        self.current_frame_holder = None;

        let mut updates = smallvec::smallvec![];

        if let Some(current_frame) = self.current_frame.take() {
            delete_frame_keys(&mut updates, current_frame);
        }

        if let Some(old_frame) = self.old_frame.take() {
            delete_frame_keys(&mut updates, old_frame);
        }

        if let Some(very_old_frame) = self.very_old_frame.take() {
            delete_frame_keys(&mut updates, very_old_frame);
        }

        if !updates.is_empty() {
            self.paint_api
                .update_images(self.webview_id.into(), updates);
            if std::env::var("FEATHER_VPROF").is_ok() {
                static M: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let m = M.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                if m % 30 == 1 {
                    eprintln!("[vprof] updates-sent m={}", m);
                }
            }
        }
    }

    pub(crate) fn set_poster_frame(&mut self, image: Option<Arc<RasterImage>>) {
        self.poster_frame = image.and_then(|image| {
            image.id.map(|image_key| MediaFrame {
                image_key,
                width: image.metadata.width as i32,
                height: image.metadata.height as i32,
                uv_key: None,
                v_key: None,
                // Poster frames are BGRA rasters — the color metadata is
                // never consulted without chroma planes.
                color_space: YuvColorSpace::Rec709,
                color_range: ColorRange::Limited,
            })
        });
    }
}


fn delete_frame_keys<A: smallvec::Array<Item = ImageUpdate>>(
    updates: &mut smallvec::SmallVec<A>,
    frame: MediaFrame,
) {
    updates.push(ImageUpdate::DeleteImage(frame.image_key));
    if let Some(uv_key) = frame.uv_key {
        updates.push(ImageUpdate::DeleteImage(uv_key));
    }
    if let Some(v_key) = frame.v_key {
        updates.push(ImageUpdate::DeleteImage(v_key));
    }
}

fn plane_descriptor(width: i32, height: i32, format: ImageFormat) -> ImageDescriptor {
    ImageDescriptor::new(width, height, format, ImageDescriptorFlags::empty())
}

impl Drop for MediaFrameRenderer {
    fn drop(&mut self) {
        self.reset();
    }
}

/// Heap-pressure valve: video frame updates are ephemeral — when the paint
/// pipeline falls behind production, the payloads back up live in unbounded
/// queues (measured: ~1GB/min growth on a software-GL macOS VM, draining only
/// when playback paused — the backup, not a leak, is what jetsam-kills long
/// sessions). When the jemalloc heap crosses the high-water mark the only
/// correct degradation is dropping frames until pressure drains; the alter-
/// native is process death. Tune with SERVO_MEM_VALVE_MB (0 disables).
fn mem_valve_high_water() -> usize {
    static VAL: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *VAL.get_or_init(|| {
        std::env::var("SERVO_MEM_VALVE_MB")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(3072)
            .saturating_mul(1024 * 1024)
    })
}

fn heap_pressure_high() -> bool {
    let high_water = mem_valve_high_water();
    if high_water == 0 {
        return false;
    }
    // Slope-gated, not level-gated: the backup signature is monotonic growth,
    // while a legitimately large heap (big pages, JS working set) sits high
    // but fluctuates. Level-gating alone freezes video permanently in any
    // session whose baseline exceeds the cap — and a paused seek's single
    // target frame must always get through. Require the heap to be over
    // high-water AND rising across consecutive checks. Hysteresis: once
    // dropping, keep dropping until the heap falls back under the cap, so
    // the drain completes instead of flapping at the boundary.
    // Throttle the epoch-refreshing stat read to coarse granularity — it is
    // a global jemalloc operation.
    struct ValveState {
        last_check: std::time::Instant,
        last_heap: usize,
        consecutive_rises: u32,
        dropping: bool,
        undrained_checks: u32,
    }
    static STATE: std::sync::OnceLock<std::sync::Mutex<ValveState>> = std::sync::OnceLock::new();
    let mut guard = STATE
        .get_or_init(|| {
            std::sync::Mutex::new(ValveState {
                last_check: std::time::Instant::now(),
                last_heap: 0,
                consecutive_rises: 0,
                dropping: false,
                undrained_checks: 0,
            })
        })
        .lock()
        .unwrap();
    if guard.last_check.elapsed() > std::time::Duration::from_millis(500) {
        let heap = servo_allocator::heap_allocated();
        if heap > guard.last_heap {
            guard.consecutive_rises += 1;
        } else {
            guard.consecutive_rises = 0;
        }
        let draining = heap < guard.last_heap;
        guard.last_heap = heap;
        guard.last_check = std::time::Instant::now();
        let was_dropping = guard.dropping;
        if was_dropping {
            if heap <= high_water {
                // Drained below the cap — reopen.
                guard.dropping = false;
                guard.undrained_checks = 0;
            } else if draining {
                // Making progress — keep dropping, reset the give-up clock.
                guard.undrained_checks = 0;
            } else {
                // Not draining: either the backup consumer is itself wedged
                // or the high heap was never video backup. Give up rather
                // than freeze video forever — the process is no worse off
                // than without the valve.
                guard.undrained_checks += 1;
                if guard.undrained_checks >= 8 {
                    guard.dropping = false;
                    guard.undrained_checks = 0;
                    guard.consecutive_rises = 0;
                    eprintln!("[memvalve] heap not draining — reopening valve (high heap is not video backup)");
                }
            }
        } else {
            guard.dropping = heap > high_water && guard.consecutive_rises >= 3;
            if guard.dropping {
                eprintln!("[memvalve] heap over high-water and rising — dropping video frames until pressure drains");
            }
        }
    }
    guard.dropping
}

impl VideoFrameRenderer for MediaFrameRenderer {
    fn render(&mut self, frame: VideoFrame) {
        if heap_pressure_high() {
            return;
        }
        // FEATHER_VPROF: sparse delivery-chain instrumentation — counts decoder
        // frames reaching the renderer and image updates sent to webrender.
        if std::env::var("FEATHER_VPROF").is_ok() {
            static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if n % 30 == 1 {
                eprintln!("[vprof] decode-frame n={} gltex={} nv12-size={}x{}", n, frame.is_gl_texture(), frame.get_width(), frame.get_height());
            }
        }
        if self.player_id.is_none() ||
            (frame.is_gl_texture() && self.glplayer_id.read().unwrap().is_none())
        {
            return;
        }

        let mut updates = smallvec::smallvec![];

        if let Some(very_old_frame) =
            std::mem::replace(&mut self.very_old_frame, self.old_frame.take())
        {
            delete_frame_keys(&mut updates, very_old_frame);
        }

        let width = frame.get_width();
        let height = frame.get_height();
        let is_nv12 = frame.is_nv12();
        let is_gl_texture = frame.is_gl_texture();

        let bgra_descriptor = plane_descriptor(width, height, ImageFormat::BGRA8);

        // NV12 frames are deinterleaved into THREE all-R8 planar payloads:
        // full-resolution luma plus half-resolution Cb and Cr planes. RG8
        // interleaved chroma is never uploaded because WebRender's shared
        // texture cache cannot allocate RG8 and panics (crash class of
        // sec1zt). The deinterleave is a quarter-resolution byte shuffle —
        // far cheaper than full color conversion — and PlanarYCbCr is a
        // natively supported WebRender YUV format.
        let nv12_planes = if is_nv12 {
            let (y, uv) = frame.get_nv12_planes();
            // Strided-copy deinterleave: per-byte push loops prevent
            // vectorization and capacity-check every byte — at 1080p the UV
            // plane is ~1MB/frame, so this cost backpressures the gst
            // streaming thread it runs on. Iterator collects let the compiler
            // batch the copies.
            let u: Vec<u8> = uv.iter().step_by(2).copied().collect();
            let v: Vec<u8> = uv.iter().skip(1).step_by(2).copied().collect();
            // Chroma planes are ceil(width/2) x ceil(height/2) for NV12 —
            // floor division skews every row of odd-width video.
            Some((
                plane_descriptor(width, height, ImageFormat::R8),
                SerializableImageData::Raw(GenericSharedMemory::from_arc_vec(y)),
                plane_descriptor((width + 1) / 2, (height + 1) / 2, ImageFormat::R8),
                SerializableImageData::Raw(GenericSharedMemory::from_vec(u)),
                SerializableImageData::Raw(GenericSharedMemory::from_vec(v)),
            ))
        } else {
            None
        };

        let external_image_data = |frame: &VideoFrame| {
            self.glplayer_id
                .read()
                .unwrap()
                .filter(|_| frame.is_gl_texture())
                .map(|glplayer_id| {
                    let texture_target = if frame.is_external_oes() {
                        ImageBufferKind::TextureExternal
                    } else {
                        ImageBufferKind::Texture2D
                    };

                    SerializableImageData::External(ExternalImageData {
                        id: ExternalImageId(glplayer_id),
                        channel_index: 0,
                        image_type: ExternalImageType::TextureHandle(texture_target),
                        normalized_uvs: false,
                    })
                })
        };

        let format_matches = self
            .current_frame
            .as_ref()
            .is_some_and(|current| (current.uv_key.is_some()) == is_nv12);
        let size_matches = self
            .current_frame
            .as_ref()
            .is_some_and(|current| current.width == width && current.height == height);

        if format_matches && size_matches {
            let current_frame = self.current_frame.as_ref().unwrap();
            if let Some((y_desc, y_data, uv_desc, u_data, v_data)) = nv12_planes {
                updates.push(ImageUpdate::UpdateImage(
                    current_frame.image_key,
                    y_desc,
                    y_data,
                    None,
                ));
                if let Some(uv_key) = current_frame.uv_key {
                    updates.push(ImageUpdate::UpdateImage(uv_key, uv_desc, u_data, None));
                }
                if let Some(v_key) = current_frame.v_key {
                    updates.push(ImageUpdate::UpdateImage(v_key, uv_desc, v_data, None));
                }
            } else if !frame.is_gl_texture() {
                updates.push(ImageUpdate::UpdateImage(
                    current_frame.image_key,
                    bgra_descriptor,
                    SerializableImageData::Raw(GenericSharedMemory::from_arc_vec(
                        frame.get_data(),
                    )),
                    None,
                ));
            } else {
                // GL video textures change in place while keeping the same
                // image key/texture handle. Without an explicit invalidation
                // the paint pipeline sees an empty image update batch and no
                // new frame is generated until unrelated input or layout.
                updates.push(ImageUpdate::ExternalImageUpdated(current_frame.image_key));
            }

            self.current_frame_holder
                .get_or_insert_with(|| FrameHolder::new(frame.clone()))
                .set(frame);

            if let Some(old_frame) = self.old_frame.take() {
                delete_frame_keys(&mut updates, old_frame);
            }
        } else {
            if let Some(current_frame) = self.current_frame.take() {
                self.old_frame = Some(current_frame);
            }

            let Some(image_key) = self.paint_api.generate_image_key_blocking(self.webview_id)
            else {
                return;
            };

            let (descriptor, image_data, uv_key, v_key) = if let Some((y_desc, y_data, uv_desc, u_data, v_data)) =
                nv12_planes
            {
                let Some(uv_image_key) =
                    self.paint_api.generate_image_key_blocking(self.webview_id)
                else {
                    return;
                };
                let Some(v_image_key) =
                    self.paint_api.generate_image_key_blocking(self.webview_id)
                else {
                    return;
                };
                updates.push(ImageUpdate::AddImage(uv_image_key, uv_desc, u_data, false));
                updates.push(ImageUpdate::AddImage(v_image_key, uv_desc, v_data, false));
                (y_desc, y_data, Some(uv_image_key), Some(v_image_key))
            } else {
                let image_data = external_image_data(&frame).unwrap_or_else(|| {
                    SerializableImageData::Raw(GenericSharedMemory::from_arc_vec(
                        frame.get_data(),
                    ))
                });
                (bgra_descriptor, image_data, None, None)
            };

            self.current_frame = Some(MediaFrame {
                image_key,
                width,
                height,
                uv_key,
                v_key,
                color_space: match frame.color_space() {
                    VideoColorSpace::Rec601 => YuvColorSpace::Rec601,
                    VideoColorSpace::Rec709 => YuvColorSpace::Rec709,
                    VideoColorSpace::Rec2020 => YuvColorSpace::Rec2020,
                    VideoColorSpace::Identity => YuvColorSpace::Identity,
                },
                color_range: match frame.color_range() {
                    VideoColorRange::Limited => ColorRange::Limited,
                    VideoColorRange::Full => ColorRange::Full,
                },
            });

            self.current_frame_holder
                .get_or_insert_with(|| FrameHolder::new(frame.clone()))
                .set(frame);

            let external_image_key = is_gl_texture.then_some(image_key);
            updates.push(ImageUpdate::AddImage(image_key, descriptor, image_data, false));
            if let Some(key) = external_image_key {
                updates.push(ImageUpdate::ExternalImageUpdated(key));
            }
        }
        self.paint_api
            .update_images(self.webview_id.into(), updates);
    }
}
