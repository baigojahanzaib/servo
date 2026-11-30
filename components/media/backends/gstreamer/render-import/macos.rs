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

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    fn IOSurfaceGetWidthOfPlane(surface: *mut std::ffi::c_void, plane: usize) -> usize;
    fn IOSurfaceGetHeightOfPlane(surface: *mut std::ffi::c_void, plane: usize) -> usize;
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

    // Color matrix coefficients derived from the caps colorimetry
    // through gstreamer's own kr_kb accessor — no hand-rolled
    // coefficient tables (which a first version of this code got
    // wrong twice: the four-int enum positions, and the bt2020≈709
    // approximation — bt2020 Kr/Kb genuinely differ and produce
    // visibly different coefficients). The limited-range scale factor
    // 255/224 converts full-range matrix coefficients to the
    // studio-swing values the shader expects:
    //   cr_r = 2(1-Kr)s   cb_b = 2(1-Kb)s
    //   cr_g = 2Kr(1-Kr)/Kg·s   cb_g = 2Kb(1-Kb)/Kg·s
    //   where Kg = 1-Kr-Kb, s = 255/224
    // verified numerically against the published bt601/bt709 rows.
    // Caps geometry is NOT authoritative for the import: during
    // resolution/quality transitions the surface's real planes can be
    // smaller than the caps claim, and CGLTexImageIOSurface2D's async
    // pixel processing then reads out of bounds — the SIGSEGV in
    // libGLImage's glgProcessPixels worker (crash-reporter evidence).
    // Clamp to the surface's actual plane geometry; a mismatch also
    // means the frame is mid-transition garbage, so dropping it
    // entirely is the correct call when the planes disagree in shape.
    let caps_width = info.width();
    let caps_height = info.height();
    let surf_w = unsafe { IOSurfaceGetWidthOfPlane(iosurface, 0) } as u32;
    let surf_h = unsafe { IOSurfaceGetHeightOfPlane(iosurface, 0) } as u32;
    if surf_w == 0 || surf_h == 0 {
        return None;
    }
    if caps_width > surf_w || caps_height > surf_h {
        eprintln!(
            "[video-import] frame dropped: caps {}x{} exceed surface plane {}x{} — mid-transition",
            caps_width, caps_height, surf_w, surf_h
        );
        return None;
    }
    let width = caps_width;
    let height = caps_height;
    let matrix = info.colorimetry().matrix();
    let coeffs = match matrix.kr_kb() {
        Ok((kr, kb)) => {
            let kg = 1.0 - kr - kb;
            let s = 255.0 / 224.0;
            let f = |v: f64| v as f32;
            (
                f(2.0 * (1.0 - kr) * s),
                f(2.0 * kr * (1.0 - kr) / kg * s),
                f(2.0 * kb * (1.0 - kb) / kg * s),
                f(2.0 * (1.0 - kb) * s),
            )
        },
        Err(_) => {
            // RGB-matrix or unknown colorimetry: the width heuristic
            // fallback (HD content is bt709 essentially always,
            // sub-720 legacy is bt601-ish).
            if width >= 720 {
                (1.793f32, 0.534f32, 0.213f32, 2.115f32)
            } else {
                (1.596f32, 0.813f32, 0.391f32, 2.018f32)
            }
        },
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
