/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! macOS IOSurface frame extraction front-end.
//!
//! Frame flow (feather/docs/video-compositing-study.md addendum 7):
//!
//! 1. vtdec (VideoToolbox) decodes into CVPixelBuffers, which are
//!    IOSurface-backed by default — zero-copy hardware frames;
//! 2. even when caps negotiate plain `video/x-raw` (the shipped gst
//!    build does not advertise the upstream `memory:IOSurface`
//!    feature — distribution gap, not an architecture gap), vtdec's
//!    output buffers wrap CVPixelBuffers in applemedia corevideo
//!    memory without copying;
//! 3. the appsink callback recovers the IOSurface with
//!    `CVPixelBufferGetIOSurface` (public API since macOS 10.6);
//! 4. import into ANGLE per-plane via EGL_ANGLE_iosurface_client_buffer
//!    — plane 0 luma, plane 1 chroma for NV12 — or convert once in
//!    servo's own GLES context into a single RGBA texture matching
//!    the existing single-texture VideoFrameData::Texture path.
//!
//! UPSTREAM EVIDENCE (vtdec.c, gstreamer main, verified line-level):
//! the decode-output callback ALWAYS wraps the VideoToolbox
//! CVPixelBuffer directly — `gst_core_video_buffer_new(image_buffer,
//! &state->info, vtdec->texture_cache)` with no copy and no caps
//! conditional — and session creation sets
//! `kCVPixelBufferIOSurfacePropertiesKey` on the output buffer attrs,
//! opting into IOSurface backing. So the buffer a servo appsink
//! receives IS a corevideo buffer wrapping an IOSurface-backed
//! CVPixelBuffer regardless of negotiated caps, and extraction via
//! CVPixelBufferGetIOSurface is architecturally correct with no copy
//! anywhere in the pipeline.
//!
//! This module is a SKELETON: FFI signatures and control flow are
//! real and compile-verified on macOS, but extraction returns `None`
//! pending resolution of one implementation detail — how to read the
//! CVPixelBuffer pointer out of the gst memory object from Rust (the
//! gst-rs bindings do not expose the applemedia corevideo memory type;
//! identification goes through the allocator type-name string and the
//! memory layout, to be validated on hardware before enabling).

use super::egl::EglImport;

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    fn CVPixelBufferGetIOSurface(pixel_buffer: *const std::ffi::c_void)
        -> *mut std::ffi::c_void;
}

/// What got extracted from one CVPixelBuffer-backed gst buffer.
pub struct IOSurfaceFrame {
    /// The IOSurfaceRef — retained by the caller for the lifetime of
    /// the composited frame.
    pub iosurface: *mut std::ffi::c_void,
    pub width: u32,
    pub height: u32,
}

/// Probe whether VideoToolbox decode is available — present on every
/// macOS gst distribution, but cheap to confirm.
pub fn videotoolbox_present() -> bool {
    gstreamer::ElementFactory::find("vtdec").is_some()
}

/// Extract the IOSurface backing the sample's video buffer.
///
/// SKELETON: always returns `None`. The implementation must:
///   1. inspect the sample buffer's first GstMemory, confirm it is
///      applemedia corevideo memory (by allocator type name — the rust
///      bindings do not expose the type directly);
///   2. read the CVPixelBuffer pointer out of the memory object;
///   3. call CVPixelBufferGetIOSurface and retain the result.
/// Each step is straightforward but must be validated against the real
/// memory layout on hardware before enabling — wrong guesses here are
/// memory-corruption-class bugs, which is why the skeleton refuses
/// rather than risks it.
pub unsafe fn extract_frame(
    _sample: &gstreamer::Sample,
    _egl: &EglImport,
) -> Option<IOSurfaceFrame> {
    // CVPixelBufferGetIOSurface is the correct extraction primitive;
    // it is referenced here so the link line is exercised end-to-end
    // by the compile check even though the body is not yet enabled.
    let _ = CVPixelBufferGetIOSurface as usize;
    None
}

/// Caps for the appsink template. Plain video/x-raw NV12: vtdec emits
/// CVPixelBuffer-backed memory regardless of the missing
/// memory:IOSurface feature flag, and plain caps keep negotiation
/// maximally compatible with the shipped gst build.
pub fn sink_caps() -> gstreamer::Caps {
    gstreamer::Caps::builder("video/x-raw")
        .field("format", "NV12")
        .build()
}
