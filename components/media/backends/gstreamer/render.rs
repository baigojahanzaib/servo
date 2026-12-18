/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::sync::Arc;

use glib::prelude::*;
use gstreamer_video::prelude::*;
use malloc_size_of_derive::MallocSizeOf;
use servo_media_gstreamer_render::Render;
use servo_media_player::PlayerError;
use servo_media_player::context::PlayerGLContext;
use servo_media_player::video::{Buffer, VideoColorRange, VideoColorSpace, VideoFrame, VideoFrameData};

#[cfg(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
))]
mod platform {
    extern crate servo_media_gstreamer_render_unix;
    pub use self::servo_media_gstreamer_render_unix::RenderUnix as Render;
    use super::*;

    pub fn create_render(gl_context: Box<dyn PlayerGLContext>) -> Option<Render> {
        Render::new(gl_context)
    }
}

// Windows and macOS use the manual-import renderer: gst-gl cannot help
// on either platform (WGL-only on Windows, CGL on macOS — neither can
// share textures with the ANGLE context servo renders through), so
// frames are imported from their native surface representations
// directly. See render-import/lib.rs and the compositing study.
#[cfg(any(target_os = "windows", target_os = "macos"))]
mod platform {
    extern crate servo_media_gstreamer_render_import;
    pub use self::servo_media_gstreamer_render_import::RenderImport as Render;
    use super::*;

    pub fn create_render(gl_context: Box<dyn PlayerGLContext>) -> Option<Render> {
        Render::new(gl_context)
    }
}

#[cfg(target_os = "android")]
mod platform {
    extern crate servo_media_gstreamer_render_android;
    pub use self::servo_media_gstreamer_render_android::RenderAndroid as Render;
    use super::*;

    pub fn create_render(gl_context: Box<dyn PlayerGLContext>) -> Option<Render> {
        Render::new(gl_context)
    }
}

#[cfg(not(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd",
    target_os = "android",
    target_os = "windows",
    target_os = "macos",
)))]
mod platform {
    use servo_media_gstreamer_render::Render as RenderTrait;
    use servo_media_player::PlayerError;
    use servo_media_player::context::PlayerGLContext;
    use servo_media_player::video::VideoFrame;

    pub struct RenderDummy();
    pub type Render = RenderDummy;

    pub fn create_render(_: Box<dyn PlayerGLContext>) -> Option<RenderDummy> {
        None
    }

    impl RenderTrait for RenderDummy {
        fn is_gl(&self) -> bool {
            false
        }

        fn build_frame(&self, _: gstreamer::Sample) -> Option<VideoFrame> {
            None
        }

        fn build_video_sink(
            &self,
            _: &gstreamer::Element,
            _: &gstreamer::Element,
        ) -> Result<(), PlayerError> {
            Err(PlayerError::Backend(
                "Not available videosink decorator".to_owned(),
            ))
        }
    }
}

#[derive(MallocSizeOf)]
struct GStreamerBuffer {
    #[ignore_malloc_size_of = "External Type"]
    frame: gstreamer_video::VideoFrame<gstreamer_video::video_frame::Readable>,
    stride: usize,
    row_bytes: usize,
    is_nv12: bool,
}

fn pack_plane(data: &[u8], stride: usize, row_bytes: usize, rows: usize) -> Vec<u8> {
    if stride == row_bytes && data.len() == row_bytes * rows {
        return data.to_vec();
    }
    // Whatever consumes VideoFrame expects packed lines, so we discard the
    // padding at the end of each line.
    let mut packed = Vec::with_capacity(row_bytes * rows);
    for row in data.chunks_exact(stride).take(rows) {
        packed.extend_from_slice(&row[..row_bytes]);
    }
    packed
}

impl Buffer for GStreamerBuffer {
    fn to_vec(&self) -> Option<VideoFrameData> {
        let data = self.frame.plane_data(0).ok()?;
        if self.is_nv12 {
            // NV12: plane 0 is full-resolution Y (row_bytes == width), plane 1
            // is half-height interleaved CbCr. The chroma row is ceil(width/2)
            // interleaved pairs — for odd widths that is width+1 bytes, NOT
            // width: copying only `width` bytes per row leaves an odd row
            // length, which flips the Cb/Cr byte parity on every alternating
            // row of the packed plane and renders as horizontal green/pink
            // striping (measured on 853-wide video). The same ceil applies
            // to the row count for odd heights.
            let height = self.frame.height() as usize;
            let width = self.frame.width() as usize;
            let uv_row_bytes = width.div_ceil(2) * 2;
            let uv_rows = height.div_ceil(2);
            let uv_stride = usize::try_from(*self.frame.plane_stride().get(1)?).ok()?;
            let uv_data = self.frame.plane_data(1).ok()?;
            let y = pack_plane(data, self.stride, self.row_bytes, height);
            let uv = pack_plane(uv_data, uv_stride, uv_row_bytes, uv_rows);
            return Some(VideoFrameData::NV12 {
                y: Arc::new(y),
                uv: Arc::new(uv),
            });
        }
        if self.stride == self.row_bytes {
            return Some(VideoFrameData::Raw(Arc::new(data.to_vec())));
        }
        Some(VideoFrameData::Raw(Arc::new(pack_plane(
            data,
            self.stride,
            self.row_bytes,
            self.frame.height() as usize,
        ))))
    }
}

#[derive(MallocSizeOf)]
pub struct GStreamerRender {
    #[ignore_malloc_size_of = "External Type"]
    render: Option<platform::Render>,
}

impl GStreamerRender {
    pub fn new(gl_context: Box<dyn PlayerGLContext>) -> Self {
        let render = platform::create_render(gl_context);

        // One-line startup diagnostic, same style as the shell's gpu-info
        // probe: which video frame path engaged, and — when it is the CPU
        // fallback — which probe failed, so first-light verification produces
        // verdicts instead of guesses. Printed once per process.
        static PROBE_ONCE: std::sync::Once = std::sync::Once::new();
        PROBE_ONCE.call_once(|| {
            let path = match render.as_ref() {
                Some(r) if r.is_gl() => "gl-zero-copy",
                _ => "cpu-fallback",
            };
            let glsinkbin = gstreamer::ElementFactory::find("glsinkbin").is_some();
            let d3d11dec = gstreamer::ElementFactory::find("d3d11h264dec").is_some();
            let vtdec = gstreamer::ElementFactory::find("vtdec").is_some() ||
                gstreamer::ElementFactory::find("vtdech264").is_some();
            eprintln!(
                "[video] render path: {path} | glsinkbin: {glsinkbin} | d3d11decode: {d3d11dec} | videotoolbox: {vtdec}"
            );
        });

        GStreamerRender { render }
    }

    pub fn is_gl(&self) -> bool {
        if let Some(render) = self.render.as_ref() {
            render.is_gl()
        } else {
            false
        }
    }

    /// ANGLE's ID3D11Device + the gst-side context for same-device
    /// injection (windows zero-copy only). Returns the raw GstContext
    /// pointer with full ownership — the caller hands it to the bus
    /// sync handler's NeedContext response exactly once per pipeline.
    #[cfg(target_os = "windows")]
    pub fn build_d3d11_injection_context(&self) -> Option<*mut std::ffi::c_void> {
        let render = self.render.as_ref()?;
        let device = render.angle_d3d11_device()?;
        let api = render.d3d11_api()?;
        unsafe {
            servo_media_gstreamer_render_import::windows::build_device_context(api, device)
        }
    }

    pub fn get_frame_from_sample(&self, sample: gstreamer::Sample) -> Option<VideoFrame> {
        // Per-frame fallback: when the GL renderer is active but cannot
        // handle THIS frame — software-decoded content carries no
        // native surface (dav1d AV1/VP9 has no VideoToolbox path, i.e.
        // much of YouTube), 10-bit chains renegotiate through
        // videoconvert which drops the corevideo meta — the CPU mapping
        // path must take the frame instead of erroring the whole
        // pipeline. Without this, activating the GL renderer regresses
        // exactly the content users watch most.
        if let Some(render) = self.render.as_ref() {
            if let Some(frame) = render.build_frame(sample.clone()) {
                return Some(frame);
            }
        }
        {
            let buffer = sample.buffer_owned()?;
            let caps = sample.caps()?;
            let info = gstreamer_video::VideoInfo::from_caps(caps).ok()?;
            // The caps colorimetry carries the bitstream-signaled conversion
            // matrix and range (h264 SPS VUI / av1 / vp9 all signal these, and
            // gstreamer propagates them onto the negotiated caps). Without
            // threading them through, planar frames are rasterized with a
            // hardcoded bt601 matrix — visibly red-shifted skin tones on all
            // bt709 content, which is virtually all modern web video.
            let colorimetry = info.colorimetry();
            let color_space = match colorimetry.matrix() {
                gstreamer_video::VideoColorMatrix::Bt709 => VideoColorSpace::Rec709,
                gstreamer_video::VideoColorMatrix::Bt601 |
                gstreamer_video::VideoColorMatrix::Fcc |
                gstreamer_video::VideoColorMatrix::Smpte240m => VideoColorSpace::Rec601,
                gstreamer_video::VideoColorMatrix::Bt2020 => VideoColorSpace::Rec2020,
                // Unknown/RGB: keep the width heuristic default the frame
                // was constructed with (HD untagged is bt709 in practice).
                _ => VideoColorSpace::default_for_width(info.width() as i32),
            };
            // Range0_255 is full-range; Range16_235 (studio swing) and
            // anything unknown are treated as limited, the safe default.
            let color_range = match colorimetry.range() {
                gstreamer_video::VideoColorRange::Range0_255 => VideoColorRange::Full,
                _ => VideoColorRange::Limited,
            };
            let frame = gstreamer_video::VideoFrame::from_buffer_readable(buffer, &info).ok()?;
            let is_nv12 = info.format() == gstreamer_video::VideoFormat::Nv12;
            let bytes_per_pixel = if is_nv12 { 1 } else { 4 }; // NV12 Y plane or BGRA
            let row_bytes = info.width() as usize * bytes_per_pixel;
            // This comes from the mapped frame, that respects GstVideoMeta.
            // Caps understate it when the decoder aligns rows, as VideoToolbox
            // does on macOS.
            let stride = usize::try_from(*frame.plane_stride().first()?)
                .ok()
                .filter(|stride| *stride >= row_bytes)?;

            VideoFrame::new(
                info.width() as i32,
                info.height() as i32,
                Arc::new(GStreamerBuffer {
                    frame,
                    stride,
                    row_bytes,
                    is_nv12,
                }),
            )
            .map(|frame| frame.with_colorimetry(color_space, color_range))
        }
    }

    pub fn setup_video_sink(
        &self,
        pipeline: &gstreamer::Element,
        mse: bool,
    ) -> Result<gstreamer_app::AppSink, PlayerError> {
        let appsink = gstreamer::ElementFactory::make("appsink")
            .build()
            .map_err(|error| PlayerError::Backend(format!("appsink creation failed: {error:?}")))?
            .downcast::<gstreamer_app::AppSink>()
            .unwrap();

        // The video appsink must not clock-synchronize, for the same reason
        // the audio appsink must not (player.rs): with sync=true basesink
        // waits on the pipeline clock before releasing samples, and when the
        // clock is marginal that wait starves — backpressuring the demuxer
        // and wedging playback dead after the first seconds (measured on
        // 1080p60 fragmented-mp4 MSE: consumption dies after ~150 frames at a
        // fixed pts, rescued completely by sync=false — sec1zt551). The
        // multiqueue backpressure paces delivery to consumption rate, and
        // servo's compositor manages presentation timing — the gst-side sync
        // wait is redundant as well as harmful. SERVO_MEDIA_SYNC restores
        // clock-sync for A/B verification.
        // Clock-sync scoping: MSE is app-fed — the application paces delivery,
        // so clock-sync in the sink is redundant as well as harmful (the
        // sec1zt551 wedge). Progressive playback is stream-fed — the clock
        // MUST pace frame release: with sync=false the pipeline free-runs at
        // decode speed (hundreds of fps for 720p), each frame queuing a
        // media-element invalidation task, and the script event loop drowns
        // so thoroughly that timers, repaints and position updates all jam
        // (measured: 50ms interval fires 5x in 17s with video vs 161x in 10s
        // without; playback frozen at frame zero despite a PLAYING pipeline).
        if (mse || std::env::var("SERVO_MEDIA_NOSYNC_PROG").is_ok()) && std::env::var("SERVO_MEDIA_SYNC").is_err() {
            appsink.set_sync(false);
        }

        // Leaky queue: never let frames back up behind a slow render
        // callback. Without this the appsink queue is unbounded — when the
        // frame consumer (CPU-path memcpy/upload, or a busy compositor) is
        // slower than the frame rate, samples accumulate in the pipeline:
        // memory grows unboundedly and video falls progressively behind
        // audio. Dropping late frames at the sink keeps playback real-time;
        // this is the standard configuration production players use.
        appsink.set_property("max-buffers", 3u32);
        // Non-leaky on purpose: presentation is clock-driven by the media
        // clock presenter (sec1zt583), so frames must queue here rather
        // than drop — dropping was correct only in the pts-blind era when
        // the sink rendered on arrival. A full queue backpressures decode
        // to playback rate, which is the desired steady state: input bytes
        // then drain at realtime, and interleaved audio coasts in its own
        // multiqueue branch indefinitely.
        appsink.set_property("drop", false);
        appsink.set_qos(false);

        if let Some(render) = self.render.as_ref() {
            render.build_video_sink(appsink.upcast_ref::<gstreamer::Element>(), pipeline)?
        } else {
            // Prefer NV12: hardware decoders (VideoToolbox) output it natively,
            // so accepting it avoids a videoconvert colorspace pass per frame,
            // and planar frames travel to webrender's YUV rasterization path.
            // BGRA remains as the fallback for sources that cannot do NV12.
            let caps = gstreamer::Caps::builder("video/x-raw")
                .field(
                    "format",
                    gstreamer::List::new([
                        gstreamer_video::VideoFormat::Nv12.to_str(),
                        gstreamer_video::VideoFormat::Bgra.to_str(),
                    ]),
                )
                .field("pixel-aspect-ratio", gstreamer::Fraction::from((1, 1)))
                .build();

            appsink.set_caps(Some(&caps));
            pipeline.set_property("video-sink", &appsink);
        };

        Ok(appsink)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(width: u32, height: u32, stride: usize) -> gstreamer::Sample {
        let row_bytes = width as usize * 4; // BGRA => 4
        let mut data = vec![0xEE_u8; stride * height as usize];
        for (y, row) in data.chunks_exact_mut(stride).enumerate() {
            row[..row_bytes].fill(y as u8 + 1);
        }
        let mut buffer = gstreamer::Buffer::from_mut_slice(data);
        gstreamer_video::VideoMeta::add_full(
            buffer.get_mut().unwrap(),
            gstreamer_video::VideoFrameFlags::empty(),
            gstreamer_video::VideoFormat::Bgra,
            width,
            height,
            &[0],
            &[stride as i32],
        )
        .unwrap();
        let caps =
            gstreamer_video::VideoInfo::builder(gstreamer_video::VideoFormat::Bgra, width, height)
                .build()
                .unwrap()
                .to_caps()
                .unwrap();
        gstreamer::Sample::builder()
            .buffer(&buffer)
            .caps(&caps)
            .build()
    }

    fn frame_data(width: u32, height: u32, stride: usize) -> Arc<Vec<u8>> {
        gstreamer::init().unwrap();
        let render = GStreamerRender { render: None };
        render
            .get_frame_from_sample(sample(width, height, stride))
            .unwrap()
            .get_data()
    }

    // VideoToolbox aligns rows to 32 bytes, so 854 BGRA pixels end up as 3424 bytes instead of 3416.
    #[test]
    fn padded_rows_are_packed() {
        let data = frame_data(854, 4, 3424);
        assert_eq!(data.len(), 3416 * 4);
        for (y, row) in data.chunks_exact(3416).enumerate() {
            assert!(row.iter().all(|byte| *byte == y as u8 + 1), "row {y}");
        }
    }

    // Normal case with no padding, ensure it does not break.
    #[test]
    fn packed_rows_are_unchanged() {
        let data = frame_data(854, 4, 3416);
        assert_eq!(data.len(), 3416 * 4);
        for (y, row) in data.chunks_exact(3416).enumerate() {
            assert!(row.iter().all(|byte| *byte == y as u8 + 1), "row {y}");
        }
    }
}
