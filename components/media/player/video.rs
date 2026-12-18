/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::sync::Arc;

use malloc_size_of::MallocSizeOf;
use malloc_size_of_derive::MallocSizeOf;

#[derive(Clone, MallocSizeOf)]
pub enum VideoFrameData {
    Raw(#[conditional_malloc_size_of] Arc<Vec<u8>>),
    Texture(u32),
    OESTexture(u32),
    /// NV12 planar video: full-resolution Y plane plus half-resolution
    /// interleaved CbCr plane, both tightly packed. The UV plane has
    /// `width` bytes per row (two bytes per horizontal sample pair).
    NV12 {
        #[conditional_malloc_size_of]
        y: Arc<Vec<u8>>,
        #[conditional_malloc_size_of]
        uv: Arc<Vec<u8>>,
    },
}

pub trait Buffer: Send + Sync + MallocSizeOf {
    fn to_vec(&self) -> Option<VideoFrameData>;
}

pub static LIVE_FRAMES: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
pub static LIVE_FRAME_BYTES: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

pub struct FrameGuard {
    bytes: i64,
}

impl FrameGuard {
    fn new(bytes: i64) -> Self {
        LIVE_FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        LIVE_FRAME_BYTES.fetch_add(bytes, std::sync::atomic::Ordering::Relaxed);
        FrameGuard { bytes }
    }
}

impl Drop for FrameGuard {
    fn drop(&mut self) {
        LIVE_FRAMES.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        LIVE_FRAME_BYTES.fetch_sub(self.bytes, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The YCbCr color conversion matrix a planar video frame must be
/// rasterized with. Mirrors webrender's `YuvColorSpace` one-to-one but is
/// defined here so the media crate stays independent of webrender.
#[derive(Clone, Copy, Debug, Eq, Hash, MallocSizeOf, PartialEq)]
pub enum VideoColorSpace {
    Rec601,
    Rec709,
    Rec2020,
    Identity,
}

/// Studio-swing (limited) vs full-range luma/chroma, mirroring webrender's
/// `ColorRange`.
#[derive(Clone, Copy, Debug, Eq, Hash, MallocSizeOf, PartialEq)]
pub enum VideoColorRange {
    Limited,
    Full,
}

impl VideoColorSpace {
    /// The untagged-content fallback: HD is bt709 essentially always,
    /// sub-720 legacy is bt601-ish — the same heuristic the macOS import
    /// path applies when the matrix is unknown.
    pub fn default_for_width(width: i32) -> Self {
        if width >= 720 {
            VideoColorSpace::Rec709
        } else {
            VideoColorSpace::Rec601
        }
    }
}

#[derive(Clone, MallocSizeOf)]
pub struct VideoFrame {
    width: i32,
    height: i32,
    data: VideoFrameData,
    color_space: VideoColorSpace,
    color_range: VideoColorRange,
    #[ignore_malloc_size_of = "Difficult"]
    _buffer: Arc<dyn Buffer>,
    #[ignore_malloc_size_of = "Difficult"]
    _guard: Arc<FrameGuard>,
}

impl VideoFrame {
    pub fn new(width: i32, height: i32, buffer: Arc<dyn Buffer>) -> Option<Self> {
        let data = buffer.to_vec()?;
        let bytes = match &data {
            VideoFrameData::Raw(v) => v.len() as i64,
            VideoFrameData::NV12 { y, uv } => (y.len() + uv.len()) as i64,
            _ => 0,
        };
        Some(VideoFrame {
            width,
            height,
            data,
            // Untagged fallback until the backend reports the caps
            // colorimetry: HD content is bt709 essentially always, sub-720
            // legacy is bt601-ish — the same heuristic the macOS import
            // path uses for unknown matrices. Video on the modern web is
            // bt709 limited almost universally, so this default only ever
            // applies to streams with genuinely missing metadata.
            color_space: VideoColorSpace::default_for_width(width),
            color_range: VideoColorRange::Limited,
            _buffer: buffer,
            _guard: Arc::new(FrameGuard::new(bytes)),
        })
    }

    /// Override the color conversion metadata with values parsed from the
    /// stream's caps/bitstream signaling (see the gstreamer backend).
    pub fn with_colorimetry(mut self, color_space: VideoColorSpace, color_range: VideoColorRange) -> Self {
        self.color_space = color_space;
        self.color_range = color_range;
        self
    }

    pub fn color_space(&self) -> VideoColorSpace {
        self.color_space
    }

    pub fn color_range(&self) -> VideoColorRange {
        self.color_range
    }

    pub fn get_width(&self) -> i32 {
        self.width
    }

    pub fn get_height(&self) -> i32 {
        self.height
    }

    pub fn get_data(&self) -> Arc<Vec<u8>> {
        match self.data {
            VideoFrameData::Raw(ref data) => data.clone(),
            _ => unreachable!("invalid raw data request for texture frame"),
        }
    }

    pub fn get_texture_id(&self) -> u32 {
        match self.data {
            VideoFrameData::Texture(data) | VideoFrameData::OESTexture(data) => data,
            _ => unreachable!("invalid texture id request for raw data frame"),
        }
    }

    pub fn is_gl_texture(&self) -> bool {
        matches!(
            self.data,
            VideoFrameData::Texture(_) | VideoFrameData::OESTexture(_)
        )
    }

    pub fn is_external_oes(&self) -> bool {
        matches!(self.data, VideoFrameData::OESTexture(_))
    }

    pub fn is_nv12(&self) -> bool {
        matches!(self.data, VideoFrameData::NV12 { .. })
    }

    pub fn get_nv12_planes(&self) -> (Arc<Vec<u8>>, Arc<Vec<u8>>) {
        match self.data {
            VideoFrameData::NV12 { ref y, ref uv } => (y.clone(), uv.clone()),
            _ => unreachable!("invalid nv12 plane request for non-nv12 frame"),
        }
    }
}

pub trait VideoFrameRenderer: Send + MallocSizeOf + 'static {
    fn render(&mut self, frame: VideoFrame);
}
