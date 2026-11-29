/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! `RenderImport` is a `Render` implementation for Windows and macOS
//! based on **manual native-surface import** — the zero-copy video
//! architecture documented in feather/docs/video-compositing-study.md
//! (addenda 6-8) and feather/docs/d3d11-video-interop-design.md.
//!
//! Why not glsinkbin: the Unix renderer delegates everything to
//! gst-gl inside a shared GL context, but that pattern is unusable
//! here — Windows gst-gl is WGL-only (cannot share with ANGLE) and
//! macOS gst-gl is CGL (servo renders through ANGLE-over-Metal). Both
//! platforms must therefore:
//!
//!   1. negotiate the native memory type directly with the appsink
//!      (memory:D3D11Memory / CVPixelBuffer-backed video/x-raw);
//!   2. extract the native surface handle in `build_frame`
//!      (windows.rs / macos.rs front-ends);
//!   3. import it into the application's ANGLE context through EGL
//!      client-buffer extensions (egl.rs — shared core);
//!   4. hand WebRender the imported texture as an external image.
//!
//! SKELETON STATUS: the crate compiles on all platforms and performs
//! real startup probing (logging what the platform offers), but the
//! extraction front-ends are not yet enabled, so `new` always returns
//! `None` and the player uses the CPU path exactly as before — zero
//! behavioral change. Enabling is a per-platform decision gated on
//! first-light probe evidence from real hardware.

use glib::prelude::*;
use servo_media_gstreamer_render::Render;
use servo_media_player::PlayerError;
use servo_media_player::context::{GlContext, NativeDisplay, PlayerGLContext};
use servo_media_player::video::VideoFrame;

mod egl;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use egl::EglImport;

pub struct RenderImport {
    #[allow(dead_code)]
    egl: EglImport,
}

impl RenderImport {
    /// Probe the platform and construct the renderer — or return
    /// `None` (CPU fallback) when any precondition fails. Every probe
    /// outcome is logged: on first-light runs these lines ARE the
    /// verdicts the sequencing documents ask for.
    pub fn new(app_gl_context: Box<dyn PlayerGLContext>) -> Option<RenderImport> {
        // The import architecture requires the application GL context
        // to be EGL (ANGLE everywhere servo runs accelerated).
        let egl_display = match (
            app_gl_context.get_gl_context(),
            app_gl_context.get_native_display(),
        ) {
            (GlContext::Egl(_), NativeDisplay::Egl(display)) => display as egl::EGLDisplay,
            _ => {
                eprintln!("[video-import] probe: app GL context is not EGL — zero-copy unavailable");
                return None;
            },
        };

        // Platform plugin probe — if the decoder side can't produce
        // native-memory frames there is nothing to import.
        #[cfg(target_os = "windows")]
        let plugin_ok = windows::d3d11_plugin_present();
        #[cfg(target_os = "macos")]
        let plugin_ok = macos::videotoolbox_present();
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let plugin_ok = false;

        eprintln!("[video-import] probe: platform decode plugin present: {plugin_ok}");

        // Resolving eglGetProcAddress requires a handle to the EGL
        // library the process already uses (ANGLE via surfman). The
        // correct library name is platform-specific and must be
        // validated on hardware — part of the first-light checklist —
        // so the skeleton stops here rather than guess.
        //
        // TODO(first-light): dlopen the ANGLE libEGL (platform-specific
        // path), resolve eglGetProcAddress, then:
        //   let egl = unsafe { EglImport::new(egl_display, proc)? };
        //   verify egl.supports_d3d11() / egl.supports_iosurface()
        //   and construct Some(RenderImport { egl }).
        let _ = egl_display;
        eprintln!(
            "[video-import] probe: skeleton — extraction front-ends not yet enabled, \
             using CPU path (zero behavioral change)"
        );
        let _ = plugin_ok;
        None
    }
}

impl Render for RenderImport {
    fn is_gl(&self) -> bool {
        true
    }

    fn build_frame(&self, sample: gstreamer::Sample) -> Option<VideoFrame> {
        // Extraction front-ends return None until enabled per-platform;
        // a None here drops the frame, which is why construction is
        // gated above — an active RenderImport must never reach this
        // code path with unimplemented extraction.
        #[cfg(target_os = "windows")]
        {
            let _frame = unsafe { windows::extract_frame(&sample, &self.egl) };
        }
        #[cfg(target_os = "macos")]
        {
            let _frame = unsafe { macos::extract_frame(&sample, &self.egl) };
        }
        let _ = sample;
        None
    }

    fn build_video_sink(
        &self,
        appsink: &gstreamer::Element,
        pipeline: &gstreamer::Element,
    ) -> Result<(), PlayerError> {
        // No glsinkbin — the whole point of this renderer is that
        // frames arrive in native memory at the appsink itself.
        #[cfg(target_os = "windows")]
        let caps = windows::sink_caps();
        #[cfg(target_os = "macos")]
        let caps = macos::sink_caps();
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let caps = gstreamer::Caps::builder("video/x-raw").build();

        appsink.set_property("caps", &caps);
        pipeline.set_property("video-sink", appsink);
        Ok(())
    }
}
