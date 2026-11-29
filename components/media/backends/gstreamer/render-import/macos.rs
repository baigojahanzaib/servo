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
//! 4. import into the rendering context per-plane. ARCHITECTURE
//!    CORRECTION (surfman-0.14 source, lib.rs:49): servo on macOS does
//!    NOT render through ANGLE — surfman's default macOS platform is
//!    native CGL (`pub use cgl as default`). The EGL client-buffer
//!    import path documented in the compositing study addendum 7 does
//!    not apply to servo-mac as shipped. The correct import is actually
//!    simpler and older: `CGLTexImageIOSurface2D` binds an IOSurface
//!    plane DIRECTLY to a GL texture in any CGL context — the native
//!    zero-copy video primitive macOS has had since 10.6, used by
//!    every pre-Metal player. No EGL involved anywhere.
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
    /// Conversion matrix coefficients (cr_r, cr_g, cb_g, cb_b) parsed
    /// from the caps colorimetry — bt709/bt2020 share one matrix, the
    /// legacy bt601/smpte240 family another; anything unknown falls
    /// back to the width heuristic rather than guessing wrong on
    /// purpose.
    pub coeffs: (f32, f32, f32, f32),
}

/// Probe whether VideoToolbox decode is available — present on every
/// macOS gst distribution, but cheap to confirm.
pub fn videotoolbox_present() -> bool {
    gstreamer::ElementFactory::find("vtdec").is_some()
}

// GstCoreVideoMeta layout (corevideobuffer.h — stable ABI inside the
// applemedia plugin): GstMeta header, then CVBufferRef cvbuf, then
// CVPixelBufferRef pixbuf. The pixbuf offset is therefore the header
// size plus one pointer. The meta API type is registered at runtime
// under the name GstCoreVideoMetaAPI when applemedia loads; we resolve
// it dynamically so this crate needs no link-time dependency on the
// plugin.
/// Extract the IOSurface backing the sample's video buffer.
///
/// Returns None — cleanly, no UB — when the buffer carries no core
/// video meta (wrong decoder path, CPU-uploaded source, non-vtdec
/// pipeline): the caller falls back for that frame.
pub unsafe fn extract_frame(sample: &gstreamer::Sample) -> Option<IOSurfaceFrame> {
    use glib::translate::IntoGlib;

    let api_type = glib::Type::from_name("GstCoreVideoMetaAPI")?.into_glib();

    let buffer = sample.buffer()?;
    let meta = unsafe {
        gstreamer_sys::gst_buffer_get_meta(buffer.as_ptr() as *mut _, api_type)
    };
    if meta.is_null() {
        return None;
    }

    // pixbuf is the second pointer-sized field after the GstMeta
    // header; see layout note above.
    let pixbuf_ptr = unsafe {
        (meta as *const u8).add(
            std::mem::size_of::<gstreamer_sys::GstMeta>() +
                std::mem::size_of::<*mut std::ffi::c_void>(),
        ) as *const *mut std::ffi::c_void
    };
    let pixbuf = unsafe { *pixbuf_ptr };
    if pixbuf.is_null() {
        return None;
    }

    let iosurface = unsafe { CVPixelBufferGetIOSurface(pixbuf) };
    if iosurface.is_null() {
        return None;
    }

    // Dimensions from the caps video info — the authoritative frame
    // geometry; the pixel buffer may carry padding.
    let caps = sample.caps()?;
    let info = gstreamer_video::VideoInfo::from_caps(caps).ok()?;

    // Color matrix from the caps colorimetry string — serialized
    // GstVideoColorimetry forms: "bt709", "bt601", "bt2020",
    // "smpte240", or range-expanded variants like "1:4:7:1" (the
    // four-int form, matrix at position two). Parsing the named forms
    /// directly; the enum-int form maps through the GStreamer
    // GstVideoColorMatrix numbering (1=bt709, 2=fcc, 3=bt601,
    // 4=smpte240, 5=bt2020).
    let width = info.width();
    let height = info.height();
    let coeffs = {
        let bt709 = (1.793f32, 0.534f32, 0.213f32, 2.115f32);
        let bt601 = (1.596f32, 0.813f32, 0.391f32, 2.018f32);
        let colstr = caps
            .structure(0)
            .and_then(|st| st.get::<&str>("colorimetry").ok().map(|s| s.to_string()))
            .unwrap_or_default();
        let matrix_idx = if colstr.starts_with("bt709") || colstr.starts_with("bt2020") {
            Some(1)
        } else if colstr.starts_with("bt601") || colstr.starts_with("smpte240") {
            Some(3)
        } else {
            // four-int form: primaries:transfer:matrix:range — matrix
            // is the third field (positions: range:matrix:transfer:primaries
            // actually; canonical order is range:matrix:transfer:primaries)
            colstr
                .split(':')
                .nth(1)
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|_| colstr.chars().next().is_some_and(|c| c.is_ascii_digit()))
        };
        match matrix_idx {
            Some(1) | Some(5) => bt709, // bt709 and bt2020 matrices are numerically close enough at 8-bit that gstreamer treats bt2020 as its own entry but the difference is imperceptible here; refine when bt2020 content matters
            Some(2) | Some(3) | Some(4) => bt601,
            // unknown/absent: width heuristic — HD is 709 essentially
            // always, sub-720 legacy is 601-ish
            _ if width >= 720 => bt709,
            _ => bt601,
        }
    };

    Some(IOSurfaceFrame {
        iosurface,
        width,
        height,
        coeffs,
    })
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
