/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

mod decoding;
mod snapshot;

use std::borrow::Cow;
use std::fmt;
use std::num::{NonZeroU8, NonZeroU32};
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use euclid::default::{Point2D, Rect, Size2D};
use image::imageops::{self, FilterType};
use image::{ImageBuffer, ImageFormat, Rgba};
use log::{debug, error};
use malloc_size_of::{
    MallocConditionalShallowSizeOf, MallocConditionalSizeOf, MallocSizeOf as MallocSizeOfTrait,
    MallocSizeOfOps,
};
use malloc_size_of_derive::MallocSizeOf;
use serde::{Deserialize, Serialize};
use servo_base::cross_process_instant::CrossProcessInstant;
use servo_base::generic_channel::GenericSharedMemory;
pub use snapshot::*;
use webrender_api::units::DeviceIntSize;
use webrender_api::{
    ImageDescriptor, ImageDescriptorFlags, ImageFormat as WebRenderImageFormat, ImageKey,
};

use crate::decoding::ServoImageDecoder;

#[derive(Clone, Copy, Debug, Deserialize, Eq, MallocSizeOf, PartialEq, Serialize)]
pub enum FilterQuality {
    /// No image interpolation (Nearest-neighbor)
    None,
    /// Low-quality image interpolation (Bilinear)
    Low,
    /// Medium-quality image interpolation (CatmullRom, Mitchell)
    Medium,
    /// High-quality image interpolation (Lanczos)
    High,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, MallocSizeOf, PartialEq, Serialize)]
pub enum PixelFormat {
    /// Luminance channel only
    K8,
    /// Luminance + alpha
    KA8,
    /// RGB, 8 bits per channel
    RGB8,
    /// RGB + alpha, 8 bits per channel
    RGBA8,
    /// BGR + alpha, 8 bits per channel
    BGRA8,
}

/// Computes image byte length, returning None if overflow occurred or the total length exceeds
/// the maximum image allocation size.
pub fn compute_rgba8_byte_length_if_within_limit(width: usize, height: usize) -> Option<usize> {
    // Maximum allowed image allocation size (2^31-1 ~ 2GB).
    const MAX_IMAGE_BYTE_LENGTH: usize = 2147483647;

    // The color components of each pixel must be stored in four sequential
    // elements in the order of red, green, blue, and then alpha.
    4usize
        .checked_mul(width)
        .and_then(|v| v.checked_mul(height))
        .filter(|v| *v <= MAX_IMAGE_BYTE_LENGTH)
}

/// Copies the rectangle of the source image to the destination image.
pub fn copy_rgba8_image(
    src_size: Size2D<u32>,
    src_rect: Rect<u32>,
    src_pixels: &[u8],
    dest_size: Size2D<u32>,
    dest_rect: Rect<u32>,
    dest_pixels: &mut [u8],
) {
    assert!(!src_rect.is_empty());
    assert!(!dest_rect.is_empty());
    assert!(Rect::from_size(src_size).contains_rect(&src_rect));
    assert!(Rect::from_size(dest_size).contains_rect(&dest_rect));
    assert!(src_rect.size == dest_rect.size);
    assert_eq!(src_pixels.len() % 4, 0);
    assert_eq!(dest_pixels.len() % 4, 0);

    if src_size == dest_size && src_rect == dest_rect {
        dest_pixels.copy_from_slice(src_pixels);
        return;
    }

    let src_first_column_start = src_rect.origin.x as usize * 4;
    let src_row_length = src_size.width as usize * 4;
    let src_first_row_start = src_rect.origin.y as usize * src_row_length;

    let dest_first_column_start = dest_rect.origin.x as usize * 4;
    let dest_row_length = dest_size.width as usize * 4;
    let dest_first_row_start = dest_rect.origin.y as usize * dest_row_length;

    let (chunk_length, chunk_count) = (
        src_rect.size.width as usize * 4,
        src_rect.size.height as usize,
    );

    for i in 0..chunk_count {
        let src = &src_pixels[src_first_row_start + i * src_row_length..][src_first_column_start..]
            [..chunk_length];
        let dest = &mut dest_pixels[dest_first_row_start + i * dest_row_length..]
            [dest_first_column_start..][..chunk_length];
        dest.copy_from_slice(src);
    }
}

/// Scales the source image to the required size, performing sampling filter algorithm.
pub fn scale_rgba8_image(
    size: Size2D<u32>,
    pixels: &[u8],
    required_size: Size2D<u32>,
    quality: FilterQuality,
) -> Option<Vec<u8>> {
    let filter = match quality {
        FilterQuality::None => FilterType::Nearest,
        FilterQuality::Low => FilterType::Triangle,
        FilterQuality::Medium => FilterType::CatmullRom,
        FilterQuality::High => FilterType::Lanczos3,
    };

    let buffer: ImageBuffer<Rgba<u8>, &[u8]> =
        ImageBuffer::from_raw(size.width, size.height, pixels)?;

    let scaled_buffer =
        imageops::resize(&buffer, required_size.width, required_size.height, filter);

    Some(scaled_buffer.into_vec())
}

/// Flips the source image vertically in place.
pub fn flip_y_rgba8_image_inplace(size: Size2D<u32>, pixels: &mut [u8]) {
    assert_eq!(pixels.len() % 4, 0);

    let row_length = size.width as usize * 4;
    let half_height = (size.height / 2) as usize;

    let (left, right) = pixels.split_at_mut(pixels.len() - row_length * half_height);

    for i in 0..half_height {
        let top = &mut left[i * row_length..][..row_length];
        let bottom = &mut right[(half_height - i - 1) * row_length..][..row_length];
        top.swap_with_slice(bottom);
    }
}

pub fn rgba8_get_rect(pixels: &[u8], size: Size2D<u32>, rect: Rect<u32>) -> Cow<'_, [u8]> {
    assert!(!rect.is_empty());
    assert!(Rect::from_size(size).contains_rect(&rect));
    assert_eq!(pixels.len() % 4, 0);
    assert_eq!(size.area() as usize, pixels.len() / 4);
    let area = rect.size.area() as usize;
    let first_column_start = rect.origin.x as usize * 4;
    let row_length = size.width as usize * 4;
    let first_row_start = rect.origin.y as usize * row_length;
    if rect.origin.x == 0 && rect.size.width == size.width || rect.size.height == 1 {
        let start = first_column_start + first_row_start;
        return Cow::Borrowed(&pixels[start..start + area * 4]);
    }
    let mut data = Vec::with_capacity(area * 4);
    for row in pixels[first_row_start..]
        .chunks(row_length)
        .take(rect.size.height as usize)
    {
        data.extend_from_slice(&row[first_column_start..][..rect.size.width as usize * 4]);
    }
    data.into()
}

// TODO(pcwalton): Speed up with SIMD, or better yet, find some way to not do this.
pub fn rgba8_byte_swap_colors_inplace(pixels: &mut [u8]) {
    assert!(pixels.len().is_multiple_of(4));
    for rgba in pixels.chunks_mut(4) {
        rgba.swap(0, 2);
    }
}

pub fn rgba8_byte_swap_and_premultiply_inplace(pixels: &mut [u8]) {
    assert!(pixels.len().is_multiple_of(4));
    for rgba in pixels.chunks_mut(4) {
        let b = rgba[0];
        rgba[0] = multiply_u8_color(rgba[2], rgba[3]);
        rgba[1] = multiply_u8_color(rgba[1], rgba[3]);
        rgba[2] = multiply_u8_color(b, rgba[3]);
    }
}

/// Returns true if the pixels were found to be completely opaque.
pub fn rgba8_premultiply_inplace(pixels: &mut [u8]) -> bool {
    assert!(pixels.len().is_multiple_of(4));
    let mut is_opaque = true;
    for rgba in pixels.as_chunks_mut::<4>().0 {
        let [r, g, b, a] = *rgba;
        // Fast path: full alpha keeps the color and zero alpha clears it.
        match a {
            u8::MAX => {},
            0 => {
                *rgba = [0; 4];
                is_opaque = false;
            },
            _ => {
                *rgba = [
                    multiply_u8_color(r, a),
                    multiply_u8_color(g, a),
                    multiply_u8_color(b, a),
                    a,
                ];
                is_opaque = false;
            },
        }
    }
    is_opaque
}

/// Returns a*b/255, rounding any fractional bits to nearest integer
/// to reduce the loss of precision after multiple consequence alpha
/// (un)premultiply operations.
#[inline(always)]
pub fn multiply_u8_color(a: u8, b: u8) -> u8 {
    let c = a as u32 * b as u32 + 128;
    ((c + (c >> 8)) >> 8) as u8
}

/// Fixed-point shift of [`RECIPROCALS`].
const RECIPROCAL_SHIFT: u32 = 31;

/// Fixed-point reciprocal of every nonzero alpha: `n * RECIPROCALS[a] >> RECIPROCAL_SHIFT`
/// is `n / a` for any `n` that fits in a `u16`.
static RECIPROCALS: [u32; 256] = {
    let mut table = [0; 256];
    let mut alpha = 1;
    while alpha < table.len() {
        table[alpha] = (1u32 << RECIPROCAL_SHIFT).div_ceil(alpha as u32);
        alpha += 1;
    }
    table
};

/// Returns `dividend / alpha` rounded down.
#[inline(always)]
const fn divide_by_alpha(dividend: u16, alpha: NonZeroU8) -> u16 {
    ((dividend as u64 * RECIPROCALS[alpha.get() as usize] as u64) >> RECIPROCAL_SHIFT) as u16
}

/// Returns `color * 255 / alpha` rounded to nearest: the inverse of [`multiply_u8_color`]
/// for any `color` up to `alpha`.
#[inline(always)]
fn unmultiply_u8_color(color: u8, alpha: NonZeroU8) -> u8 {
    // Adding half the divisor rounds to nearest.
    let dividend = color as u16 * 255 + (alpha.get() / 2) as u16;
    divide_by_alpha(dividend, alpha) as u8
}

pub fn clip(
    mut origin: Point2D<i32>,
    mut size: Size2D<u32>,
    surface: Size2D<u32>,
) -> Option<Rect<u32>> {
    if origin.x < 0 {
        size.width = size.width.saturating_sub(-origin.x as u32);
        origin.x = 0;
    }
    if origin.y < 0 {
        size.height = size.height.saturating_sub(-origin.y as u32);
        origin.y = 0;
    }
    let origin = Point2D::new(origin.x as u32, origin.y as u32);
    Rect::new(origin, size)
        .intersection(&Rect::from_size(surface))
        .filter(|rect| !rect.is_empty())
}

#[derive(PartialEq)]
pub enum EncodedImageType {
    Png,
    Jpeg,
    Webp,
}

impl From<&str> for EncodedImageType {
    // From: https://html.spec.whatwg.org/multipage/#serialising-bitmaps-to-a-file
    // User agents must support PNG ("image/png"). User agents may support other
    // types. If the user agent does not support the requested type, then it
    // must create the file using the PNG format.
    // Anything different than image/jpeg or image/webp is thus treated as PNG.
    fn from(mime_string: &str) -> Self {
        if mime_string.eq_ignore_ascii_case("image/jpeg") {
            Self::Jpeg
        } else if mime_string.eq_ignore_ascii_case("image/webp") {
            Self::Webp
        } else {
            Self::Png
        }
    }
}

impl EncodedImageType {
    pub fn as_mime_type(&self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }
}

/// Whether this response passed any CORS checks, and is thus safe to read from
/// in cross-origin environments.
#[derive(Clone, Copy, Debug, Deserialize, MallocSizeOf, PartialEq, Serialize)]
pub enum CorsStatus {
    /// The response is either same-origin or cross-origin but passed CORS checks.
    Safe,
    /// The response is cross-origin and did not pass CORS checks. It is unsafe
    /// to expose pixel data to the requesting environment.
    Unsafe,
}

#[derive(Clone, MallocSizeOf, PartialEq)]
pub enum Repeat {
    Infinite,
    Finite(NonZeroU32),
}
/// A version of [`RasterImage`] that can be sent across IPC channels.
#[derive(Clone, Debug, Deserialize, MallocSizeOf, Serialize)]
pub struct SharedRasterImage {
    pub metadata: ImageMetadata,
    pub format: PixelFormat,
    pub id: Option<ImageKey>,
    pub cors_status: CorsStatus,
    #[conditional_malloc_size_of]
    pub bytes: Arc<GenericSharedMemory>,
    pub frames: Vec<ImageFrame>,
    /// Whether or not all of the frames of this image are opaque.
    pub is_opaque: bool,
}

/// Decoded-byte residency for image-memory eviction. Interior-mutable inside the
/// shared RasterImage so every pin holder observes eviction through the same allocation
/// (the arc-swap-at-cache-level design cannot work — see FEATHER_MEMORY).
/// Global resident decoded-byte counter across all pipelines — the enforcement
/// budget must be global because heavy-site memory distributes across many small
/// iframe pipelines, each individually under any per-pipeline limit.
pub static GLOBAL_RESIDENT_DECODED_BYTES: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

/// Decoded byte buffer whose global residency accounting is Drop-balanced:
/// construction increments GLOBAL_RESIDENT_DECODED_BYTES, drop decrements —
/// covering every exit path (eviction swap, image drop, cache removal) with
/// no manual accounting at any call site.
#[derive(Clone)]
pub struct ResidentBytes(pub Arc<Vec<u8>>);

impl ResidentBytes {
    pub fn new(bytes: Arc<Vec<u8>>) -> Self {
        GLOBAL_RESIDENT_DECODED_BYTES.fetch_add(bytes.len(), std::sync::atomic::Ordering::Relaxed);
        Self(bytes)
    }
}

impl Drop for ResidentBytes {
    fn drop(&mut self) {
        GLOBAL_RESIDENT_DECODED_BYTES
            .fetch_sub(self.0.len(), std::sync::atomic::Ordering::Relaxed);
    }
}

impl std::ops::Deref for ResidentBytes {
    type Target = Arc<Vec<u8>>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

pub enum DecodedBytes {
    Resident(ResidentBytes),
    Evicted,
}

/// Geometric visibility record for one image key (image-memory eviction stage 2b).
/// Written by layout at display-list-build time and on scroll-offset updates;
/// read by the net image cache at eviction time. Coordinates are CSS pixels in
/// the scrolled content space of the root pipeline (v1 approximation: nested
/// scrollers and transforms are not accounted — feed-style root scrolling is exact).
pub struct ImageGeometryRecord {
    /// The pipeline whose layout produced this record — scroll-driven
    /// verdict recomputation is per-pipeline: an iframe scrolling must
    /// never rewrite the verdicts of the parent document's images (they
    /// live in a different content space with a different scroll offset).
    pub pipeline_id: webrender_api::PipelineId,
    /// [min_x, min_y, max_x, max_y] in content space.
    pub content_rect: [f32; 4],
    /// Layout-maintained verdict: intersects viewport +/- re-upload margin
    /// (1x viewport — the TIGHT margin, drives scroll-triggered re-upload).
    pub near_viewport: bool,
    /// Layout-maintained verdict: intersects viewport +/- eviction-protection
    /// margin (2x viewport — the WIDE margin, protects from eviction). The band
    /// between the two margins is the hysteresis band: images inside it are
    /// neither re-uploaded nor evicted, so fast scrolling across the boundary
    /// cannot thrash evict/re-decode cycles.
    pub eviction_protected: bool,
}

pub static IMAGE_GEOMETRY: std::sync::LazyLock<
    std::sync::RwLock<std::collections::HashMap<ImageKey, ImageGeometryRecord>>,
> = std::sync::LazyLock::new(|| std::sync::RwLock::new(std::collections::HashMap::new()));

/// Retire visibility records belonging to a destroyed layout pipeline.
pub fn remove_pipeline_image_geometry(pipeline: webrender_api::PipelineId) {
    // Avoid initializing the global registry if image eviction is disabled.
    if *IMGMEM_ENABLED {
        retain_other_pipeline_geometry(&mut IMAGE_GEOMETRY.write().unwrap(), pipeline);
    }
}

fn retain_other_pipeline_geometry(
    registry: &mut std::collections::HashMap<ImageKey, ImageGeometryRecord>,
    pipeline: webrender_api::PipelineId,
) {
    registry.retain(|_, record| record.pipeline_id != pipeline);
}

#[cfg(test)]
mod image_geometry_retirement_tests {
    use super::*;

    fn record(pipeline_id: webrender_api::PipelineId, protected: bool) -> ImageGeometryRecord {
        ImageGeometryRecord {
            pipeline_id,
            content_rect: [0.0, 0.0, 100.0, 100.0],
            near_viewport: protected,
            eviction_protected: protected,
        }
    }

    #[test]
    fn retired_pipeline_does_not_remove_live_pipeline_geometry() {
        let retired = webrender_api::PipelineId(1, 1);
        let live = webrender_api::PipelineId(1, 2);
        let a = ImageKey::new(webrender_api::IdNamespace(42), 1);
        let b = ImageKey::new(webrender_api::IdNamespace(42), 2);
        let c = ImageKey::new(webrender_api::IdNamespace(42), 3);
        let mut registry = std::collections::HashMap::from([
            (a, record(retired, true)),
            (b, record(retired, false)),
            (c, record(live, true)),
        ]);
        retain_other_pipeline_geometry(&mut registry, retired);
        assert_eq!(registry.len(), 1);
        assert!(registry[&c].eviction_protected);
        assert!(registry[&c].near_viewport);
        assert_eq!(registry[&c].pipeline_id, live);
        retain_other_pipeline_geometry(&mut registry, retired);
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn repeated_pipeline_churn_leaves_no_geometry_entries() {
        let mut registry = std::collections::HashMap::new();
        let namespace = webrender_api::IdNamespace(42);
        for i in 1..=1000 {
            let pipeline = webrender_api::PipelineId(1, i);
            registry.insert(ImageKey::new(namespace, i), record(pipeline, true));
            retain_other_pipeline_geometry(&mut registry, pipeline);
            assert!(registry.is_empty());
        }
    }
}

/// True when FEATHER_IMGMEM eviction machinery is active — read once.
pub static IMGMEM_ENABLED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
    std::env::var("FEATHER_IMGMEM")
        .map(|v| v != "0")
        .unwrap_or(true)
});

/// Number of animation frames uploaded to WebRender in one contiguous window.
/// Bounding the window prevents long animations from pinning their entire decoded
/// frame sequence in the compositor for the lifetime of the image key.
pub const ANIMATED_IMAGE_UPLOAD_WINDOW_FRAMES: usize = 16;

/// First frame of the deterministic upload window containing `frame_index`.
pub fn animated_image_upload_window_start(frame_index: usize) -> usize {
    (frame_index / ANIMATED_IMAGE_UPLOAD_WINDOW_FRAMES) * ANIMATED_IMAGE_UPLOAD_WINDOW_FRAMES
}

#[derive(Clone)]
pub struct RasterImage {
    pub metadata: ImageMetadata,
    pub format: PixelFormat,
    pub id: Option<ImageKey>,
    pub cors_status: CorsStatus,
    pub load_time: Option<CrossProcessInstant>,
    /// Interior-mutable decoded residency — shared across clones so eviction is
    /// visible to every pin holder through the same logical image.
    pub decoded_residency: std::sync::Arc<std::sync::RwLock<DecodedBytes>>,
    /// Encoded source bytes retained for re-decode after decoded-byte eviction
    /// (image memory eviction: decoded bytes are ~10-20x larger, so retaining
    /// the source is cheap insurance for re-materialization).
    pub encoded_bytes: Option<Arc<Vec<u8>>>,
    pub frames: Vec<ImageFrame>,
    /// Whether or not all of the frames of this image are opaque.
    pub is_opaque: bool,
    /// The loop count for this image's animation. For animated images, this
    /// has a default value of `Repeat::Infinite` (if no loop count is specified in
    /// the image).  For images that do not animate, this will be `None`.
    pub loop_count: Option<Repeat>,
}

fn sensible_delay(delay: Duration) -> Duration {
    // Very small timeout values are problematic for two reasons: we don't want
    // to burn energy redrawing animated images extremely fast, and broken tools
    // generate these values when they actually want a "default" value, so such
    // images won't play back right without normalization.
    // https://searchfox.org/firefox-main/rev/c79acad610ddbb31bd92e837e056b53716f5ccf2/image/FrameTimeout.h#35
    if delay <= Duration::from_millis(10) {
        Duration::from_millis(100)
    } else {
        delay
    }
}

#[derive(Clone, Debug, Deserialize, MallocSizeOf, Serialize)]
pub struct ImageFrame {
    pub delay: Option<Duration>,
    /// References a range of the `bytes` field from the image that this
    /// frame belongs to.
    pub byte_range: Range<usize>,
    pub width: u32,
    pub height: u32,
}

impl ImageFrame {
    pub fn delay(&self) -> Option<Duration> {
        self.delay.map(sensible_delay)
    }
}

impl RasterImage {
    pub fn should_animate(&self) -> bool {
        self.frames.len() > 1
    }

    pub fn as_snapshot(&self) -> Snapshot {
        let size = Size2D::new(self.metadata.width, self.metadata.height);
        let format = match self.format {
            PixelFormat::BGRA8 => SnapshotPixelFormat::BGRA,
            PixelFormat::RGBA8 => SnapshotPixelFormat::RGBA,
            pixel_format => {
                unimplemented!("unsupported pixel format ({pixel_format:?})");
            },
        };

        let alpha_mode = SnapshotAlphaMode::Transparent {
            premultiplied: true,
        };

        Snapshot::from_arc_vec(
            size.cast(),
            format,
            alpha_mode,
            self.materialize_decoded(),
            self.frames[0].byte_range.clone(),
        )
    }

    /// Materialize the decoded byte buffer, re-decoding from the retained encoded
    /// source if it was evicted. This is the ONLY correct way to read decoded bytes
    /// once image-memory eviction is active. Synchronous v1: re-decode happens on
    /// the calling thread (async predictive re-decode is a later refinement).
    pub fn materialize_decoded(&self) -> Arc<Vec<u8>> {
        {
            let guard = self.decoded_residency.read().unwrap();
            if let DecodedBytes::Resident(ref bytes) = *guard {
                return bytes.0.clone();
            }
        }
        let mut guard = self.decoded_residency.write().unwrap();
        // Re-check after upgrading: another thread may have materialized first.
        if let DecodedBytes::Resident(ref bytes) = *guard {
            return bytes.0.clone();
        }
        let encoded = self
            .encoded_bytes
            .as_ref()
            .expect("Evicted image without retained encoded bytes");
        let redecoded = load_from_memory(encoded, self.cors_status)
            .expect("Re-decode of previously-decoded image failed");
        // The constructor already placed the bytes in Resident state and
        // accounted them globally — MOVE the accounting token out of the
        // temporary image rather than double-counting a fresh one.
        let token = match std::mem::replace(
            &mut *redecoded.decoded_residency.write().unwrap(),
            DecodedBytes::Evicted,
        ) {
            DecodedBytes::Resident(token) => token,
            DecodedBytes::Evicted => unreachable!("freshly decoded image is resident"),
        };
        let bytes = token.0.clone();
        *guard = DecodedBytes::Resident(token);
        bytes
    }

    /// Evict decoded bytes when encoded bytes were retained for re-decode.
    /// Returns the number of bytes freed.
    pub fn evict_decoded(&self) -> usize {
        if self.encoded_bytes.is_none() {
            return 0;
        }
        let mut guard = self.decoded_residency.write().unwrap();
        match std::mem::replace(&mut *guard, DecodedBytes::Evicted) {
            // The dropped token decrements the global counter itself.
            DecodedBytes::Resident(bytes) => bytes.0.len(),
            DecodedBytes::Evicted => 0,
        }
    }

    /// Resident decoded byte count, 0 if evicted — used by the eviction budget.
    pub fn resident_decoded_len(&self) -> usize {
        match &*self.decoded_residency.read().unwrap() {
            DecodedBytes::Resident(bytes) => bytes.len(),
            DecodedBytes::Evicted => 0,
        }
    }

    pub fn frame_data(&self, index: usize) -> Option<&ImageFrame> {
        self.frames.get(index)
    }

    fn animation_window_bounds(&self, frame_index: usize) -> (usize, usize) {
        let start = animated_image_upload_window_start(frame_index);
        (
            start,
            (start + ANIMATED_IMAGE_UPLOAD_WINDOW_FRAMES).min(self.frames.len()),
        )
    }

    /// Copy one contiguous animation upload window out of the resident full decode,
    /// or stream-decode just that window from the encoded source after eviction.
    /// Animated decoders are stateful, so the streaming path still pays the CPU cost
    /// of decoding preceding frames, but their pixel buffers are dropped immediately.
    fn animation_window_bytes(&self, first_frame: usize, end_frame: usize) -> Vec<u8> {
        let byte_start = self.frames[first_frame].byte_range.start;
        let byte_end = self.frames[end_frame - 1].byte_range.end;
        {
            let guard = self.decoded_residency.read().unwrap();
            if let DecodedBytes::Resident(ref bytes) = *guard {
                if byte_end <= bytes.len() {
                    return bytes[byte_start..byte_end].to_vec();
                }
            }
        }

        let encoded = self
            .encoded_bytes
            .as_ref()
            .expect("Evicted animated image without retained encoded bytes");
        let bytes = decoding::decode_animated_image_window(encoded, first_frame, end_frame)
            .expect("Re-decode of animation window failed");
        debug_assert_eq!(bytes.len(), byte_end - byte_start);
        bytes
    }

    fn webrender_frame_offset(&self, frame_index: usize) -> i32 {
        let frame = self
            .frames
            .get(frame_index)
            .unwrap_or_else(|| panic!("Asked for a frame that did not exist: {frame_index:?}"));
        if !self.should_animate() {
            return frame.byte_range.start as i32;
        }
        let window_start = animated_image_upload_window_start(frame_index);
        (frame.byte_range.start - self.frames[window_start].byte_range.start) as i32
    }

    fn webrender_shared_memory_for_frame(&self, frame_index: usize) -> GenericSharedMemory {
        if !self.should_animate() {
            return GenericSharedMemory::from_arc_vec(self.materialize_decoded());
        }
        let (first_frame, end_frame) = self.animation_window_bounds(frame_index);
        GenericSharedMemory::from_vec(self.animation_window_bytes(first_frame, end_frame))
    }

    /// Returns tuple containing three items:
    ///   - An [`ImageDescriptor`] descriptor used to describe this image to WebRender
    ///   - A [`GenericSharedMemory`] containing the image data
    ///  - Whether or not this image should be cached in the `Painter` animating image cache.
    pub fn webrender_image_descriptor_and_data_for_frame(
        &self,
        frame_index: usize,
    ) -> (ImageDescriptor, GenericSharedMemory, bool) {
        let frame = self
            .frames
            .get(frame_index)
            .unwrap_or_else(|| panic!("Asked for a frame that did not exist: {frame_index:?}"));

        let (format, data, should_animate) = match self.format {
            PixelFormat::BGRA8 => (
                WebRenderImageFormat::BGRA8,
                self.webrender_shared_memory_for_frame(frame_index),
                self.should_animate(),
            ),
            PixelFormat::RGBA8 => (
                WebRenderImageFormat::RGBA8,
                self.webrender_shared_memory_for_frame(frame_index),
                self.should_animate(),
            ),
            PixelFormat::RGB8 => {
                let decoded = self.materialize_decoded();
                let frame_bytes = &decoded[frame.byte_range.clone()];
                let mut bytes = Vec::with_capacity(frame_bytes.len() / 3 * 4);
                for rgb in frame_bytes.chunks(3) {
                    bytes.extend_from_slice(&[rgb[2], rgb[1], rgb[0], 0xff]);
                }
                (
                    WebRenderImageFormat::BGRA8,
                    GenericSharedMemory::from_vec(bytes),
                    // As we are transforming each frame individually we cache all frames
                    // in the painter and adjust the offset, therefore this image should not
                    // be added to the Painter's image cache.
                    false,
                )
            },
            PixelFormat::K8 | PixelFormat::KA8 => {
                panic!("Not support by webrender yet");
            },
        };
        let mut flags = ImageDescriptorFlags::ALLOW_MIPMAPS;
        flags.set(ImageDescriptorFlags::IS_OPAQUE, self.is_opaque);

        let size = DeviceIntSize::new(self.metadata.width as i32, self.metadata.height as i32);
        let descriptor = ImageDescriptor {
            size,
            stride: None,
            format,
            offset: self.webrender_frame_offset(frame_index),
            flags,
        };
        (descriptor, data, should_animate)
    }

    /// For animations the image already exists in a cache in 'Painter'. We just send the description.
    /// Currently we do not support 'PixelFormat::RGB8'
    pub fn webrender_image_descriptor_and_offset_for_frame(
        &self,
        frame_index: usize,
    ) -> Option<ImageDescriptor> {
        if self.format == PixelFormat::RGB8 ||
            self.format == PixelFormat::K8 ||
            self.format == PixelFormat::KA8
        {
            return None;
        }
        let format = match self.format {
            PixelFormat::BGRA8 => WebRenderImageFormat::BGRA8,
            PixelFormat::RGBA8 => WebRenderImageFormat::RGBA8,
            PixelFormat::RGB8 => WebRenderImageFormat::BGRA8,
            PixelFormat::KA8 | PixelFormat::K8 => {
                error!("Pixel format currently not supported");
                return None;
            },
        };
        let mut flags = ImageDescriptorFlags::ALLOW_MIPMAPS;
        flags.set(ImageDescriptorFlags::IS_OPAQUE, self.is_opaque);

        let size = DeviceIntSize::new(self.metadata.width as i32, self.metadata.height as i32);
        let descriptor = ImageDescriptor {
            size,
            stride: None,
            format,
            offset: self.webrender_frame_offset(frame_index),
            flags,
        };
        Some(descriptor)
    }

    pub fn to_shared(&self) -> Arc<SharedRasterImage> {
        Arc::new(SharedRasterImage {
            metadata: self.metadata,
            format: self.format,
            id: self.id,
            cors_status: self.cors_status,
            bytes: Arc::new(GenericSharedMemory::from_arc_vec(self.materialize_decoded())),
            frames: self.frames.clone(),
            is_opaque: self.is_opaque,
        })
    }
}

impl MallocSizeOfTrait for RasterImage {
    fn size_of(&self, ops: &mut MallocSizeOfOps) -> usize {
        // Frame metadata is cloned with RasterImage, while decoded residency
        // is shared. Measure the former for every clone and the Arc/RwLock
        // allocation only once per traversal, independently of the byte Arc.
        let mut total = self.frames.size_of(ops);
        total += self.decoded_residency.conditional_shallow_size_of(ops);
        total += self.encoded_bytes.conditional_size_of(ops);
        // A writer mid-eviction must not stall the measurement thread: a
        // blocked reporter is worse than a skipped one, so treat contention
        // as missing coverage rather than waiting for the lock.
        if let Ok(guard) = self.decoded_residency.try_read() {
            if let DecodedBytes::Resident(ref bytes) = *guard {
                total += bytes.0.conditional_size_of(ops);
            }
        }
        total
    }
}

impl fmt::Debug for RasterImage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "Image {{ width: {}, height: {}, format: {:?}, ..., id: {:?} }}",
            self.metadata.width, self.metadata.height, self.format, self.id
        )
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, MallocSizeOf, PartialEq, Serialize)]
pub struct ImageMetadata {
    pub width: u32,
    pub height: u32,
}

// FIXME: Images must not be copied every frame. Instead we should atomically
// reference count them.

pub fn load_from_memory(buffer: &[u8], cors_status: CorsStatus) -> Option<RasterImage> {
    if buffer.is_empty() {
        return None;
    }

    let image_fmt_result = detect_image_format(buffer);
    match image_fmt_result {
        Err(msg) => {
            debug!("{}", msg);
            None
        },
        Ok(format) => {
            let Ok(image_decoder) = decoding::DefaultImageDecoder::make_decoder(format, buffer)
            else {
                return None;
            };

            let mut image = if image_decoder.is_animated() {
                decoding::decode_animated_image(cors_status, image_decoder.animated_decoder())
            } else {
                decoding::decode_static_image(cors_status, image_decoder.decoder())
            };
            if let Some(ref mut image) = image {
                image.encoded_bytes = Some(Arc::new(buffer.to_vec()));
            }
            image
        },
    }
}

// https://developer.mozilla.org/en-US/docs/Web/HTML/Element/img
pub fn detect_image_format(buffer: &[u8]) -> Result<ImageFormat, &str> {
    if is_gif(buffer) {
        Ok(ImageFormat::Gif)
    } else if is_jpeg(buffer) {
        Ok(ImageFormat::Jpeg)
    } else if is_png(buffer) {
        Ok(ImageFormat::Png)
    } else if is_webp(buffer) {
        Ok(ImageFormat::WebP)
    } else if is_bmp(buffer) {
        Ok(ImageFormat::Bmp)
    } else if is_ico(buffer) {
        Ok(ImageFormat::Ico)
    } else if is_avif(buffer) {
        Ok(ImageFormat::Avif)
    } else {
        Err("Image Format Not Supported")
    }
}

/// AVIF images are ISOBMFF files: bytes 4..8 are "ftyp" and the major brand at
/// bytes 8..12 is "avif" or "avis" (or "avif" appears among compatible brands).
fn is_avif(buffer: &[u8]) -> bool {
    if buffer.len() < 12 {
        return false;
    }
    if &buffer[4..8] != b"ftyp" {
        return false;
    }
    let major = &buffer[8..12];
    if major == b"avif" || major == b"avis" {
        return true;
    }
    // Scan compatible brands (4-byte entries after the minor version at 12..16).
    buffer
        .get(16..)
        .map(|rest| rest.chunks(4).any(|c| c == b"avif"))
        .unwrap_or(false)
}

pub fn unmultiply_inplace<const SWAP_RB: bool>(pixels: &mut [u8]) {
    let (chunks, remainder) = pixels.as_chunks_mut::<4>();
    debug_assert!(remainder.is_empty());
    for rgba in chunks {
        let Some(a) = NonZeroU8::new(rgba[3]) else {
            continue;
        };
        if a != NonZeroU8::MAX {
            rgba[0] = unmultiply_u8_color(rgba[0], a);
            rgba[1] = unmultiply_u8_color(rgba[1], a);
            rgba[2] = unmultiply_u8_color(rgba[2], a);
        }
        if SWAP_RB {
            rgba.swap(0, 2);
        }
    }
}

#[repr(u8)]
pub enum Multiply {
    None = 0,
    PreMultiply = 1,
    UnMultiply = 2,
}

pub fn transform_inplace(pixels: &mut [u8], multiply: Multiply, swap_rb: bool, clear_alpha: bool) {
    match (multiply, swap_rb, clear_alpha) {
        (Multiply::None, true, true) => generic_transform_inplace::<0, true, true>(pixels),
        (Multiply::None, true, false) => generic_transform_inplace::<0, true, false>(pixels),
        (Multiply::None, false, true) => generic_transform_inplace::<0, false, true>(pixels),
        (Multiply::None, false, false) => generic_transform_inplace::<0, false, false>(pixels),
        (Multiply::PreMultiply, true, true) => generic_transform_inplace::<1, true, true>(pixels),
        (Multiply::PreMultiply, true, false) => generic_transform_inplace::<1, true, false>(pixels),
        (Multiply::PreMultiply, false, true) => generic_transform_inplace::<1, false, true>(pixels),
        (Multiply::PreMultiply, false, false) => {
            generic_transform_inplace::<1, false, false>(pixels)
        },
        (Multiply::UnMultiply, true, true) => generic_transform_inplace::<2, true, true>(pixels),
        (Multiply::UnMultiply, true, false) => generic_transform_inplace::<2, true, false>(pixels),
        (Multiply::UnMultiply, false, true) => generic_transform_inplace::<2, false, true>(pixels),
        (Multiply::UnMultiply, false, false) => {
            generic_transform_inplace::<2, false, false>(pixels)
        },
    }
}

pub fn generic_transform_inplace<
    const MULTIPLY: u8, // 1 premultiply, 2 unmultiply
    const SWAP_RB: bool,
    const CLEAR_ALPHA: bool,
>(
    pixels: &mut [u8],
) {
    let (chunks, remainder) = pixels.as_chunks_mut::<4>();
    debug_assert!(remainder.is_empty());
    for rgba in chunks {
        match MULTIPLY {
            1 => {
                let a = rgba[3];

                rgba[0] = multiply_u8_color(rgba[0], a);
                rgba[1] = multiply_u8_color(rgba[1], a);
                rgba[2] = multiply_u8_color(rgba[2], a);
            },
            2 => {
                let a = rgba[3];

                if let Some(a) = NonZeroU8::new(a) &&
                    a != NonZeroU8::MAX
                {
                    rgba[0] = unmultiply_u8_color(rgba[0], a);
                    rgba[1] = unmultiply_u8_color(rgba[1], a);
                    rgba[2] = unmultiply_u8_color(rgba[2], a);
                }
            },
            _ => {},
        }
        if SWAP_RB {
            rgba.swap(0, 2);
        }
        if CLEAR_ALPHA {
            rgba[3] = u8::MAX;
        }
    }
}

fn is_gif(buffer: &[u8]) -> bool {
    buffer.starts_with(b"GIF87a") || buffer.starts_with(b"GIF89a")
}

fn is_jpeg(buffer: &[u8]) -> bool {
    buffer.starts_with(&[0xff, 0xd8, 0xff])
}

fn is_png(buffer: &[u8]) -> bool {
    buffer.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A])
}

fn is_bmp(buffer: &[u8]) -> bool {
    buffer.starts_with(&[0x42, 0x4D])
}

fn is_ico(buffer: &[u8]) -> bool {
    buffer.starts_with(&[0x00, 0x00, 0x01, 0x00])
}

fn is_webp(buffer: &[u8]) -> bool {
    // https://developers.google.com/speed/webp/docs/riff_container
    // First four bytes: `RIFF`, header size 12 bytes
    if !buffer.starts_with(b"RIFF") || buffer.len() < 12 {
        return false;
    }
    let size: [u8; 4] = [buffer[4], buffer[5], buffer[6], buffer[7]];
    // Bytes 4..8 are a little endian u32 indicating
    // > The size of the file in bytes, starting at offset 8.
    // > The maximum value of this field is 2^32 minus 10 bytes and thus the size
    // > of the whole file is at most 4 GiB minus 2 bytes.
    let len: usize = u32::from_le_bytes(size) as usize;
    buffer[8..].len() >= len && &buffer[8..12] == b"WEBP"
}

#[cfg(test)]
mod test {
    use super::detect_image_format;

    #[test]
    fn test_supported_images() {
        let gif1 = [b'G', b'I', b'F', b'8', b'7', b'a'];
        let gif2 = [b'G', b'I', b'F', b'8', b'9', b'a'];
        let jpeg = [0xff, 0xd8, 0xff];
        let png = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        let webp = [
            b'R', b'I', b'F', b'F', 0x04, 0x00, 0x00, 0x00, b'W', b'E', b'B', b'P',
        ];
        let bmp = [0x42, 0x4D];
        let ico = [0x00, 0x00, 0x01, 0x00];
        let junk_format = [0x01, 0x02, 0x03, 0x04, 0x05];

        assert!(detect_image_format(&gif1).is_ok());
        assert!(detect_image_format(&gif2).is_ok());
        assert!(detect_image_format(&jpeg).is_ok());
        assert!(detect_image_format(&png).is_ok());
        assert!(detect_image_format(&webp).is_ok());
        assert!(detect_image_format(&bmp).is_ok());
        assert!(detect_image_format(&ico).is_ok());
        assert!(detect_image_format(&junk_format).is_err());
    }
}

#[cfg(test)]
mod memory_report_tests {
    use super::*;

    // Count heap allocations, rather than depending on platform malloc size
    // classes. The callback only receives pointers to real allocations.
    unsafe extern "C" fn one_allocation(_: *const std::ffi::c_void) -> usize {
        1
    }

    #[test]
    fn raster_metadata_is_measured_and_shared_residency_is_deduplicated() {
        let image = RasterImage {
            metadata: ImageMetadata { width: 1, height: 1 },
            format: PixelFormat::RGBA8,
            id: None,
            cors_status: CorsStatus::Unsafe,
            load_time: None,
            decoded_residency: Arc::new(std::sync::RwLock::new(DecodedBytes::Evicted)),
            encoded_bytes: None,
            frames: vec![ImageFrame {
                delay: None,
                byte_range: 0..4,
                width: 1,
                height: 1,
            }],
            is_opaque: false,
            loop_count: None,
        };
        let other = image.clone();
        let mut seen = std::collections::HashSet::new();
        let mut ops = MallocSizeOfOps::new(
            one_allocation,
            None,
            Some(Box::new(move |ptr| !seen.insert(ptr))),
        );
        assert_eq!(image.size_of(&mut ops), 2);
        // A cloned frame Vec owns separate storage; the lock allocation is
        // shared and must not be counted again.
        assert_eq!(other.size_of(&mut ops), 1);
    }
}
