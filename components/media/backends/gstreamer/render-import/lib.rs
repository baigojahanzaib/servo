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

#[cfg(target_os = "macos")]
mod cgl;
mod egl;
#[cfg(target_os = "macos")]
mod macos;

/// Serializes conversion across players. Every player gets its own
/// RenderImport instance, but all share the single media-dedicated CGL
/// context — and a GL context may be current on only one thread at a
/// time. Concurrent videos (a feed with several playing clips) would
/// otherwise race the currency switch and corrupt each other's GL
/// state. Conversion is a sub-millisecond blit, so contention cost is
/// negligible.
#[cfg(any(target_os = "macos", target_os = "windows"))]
static CONVERSION_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
#[cfg(target_os = "windows")]
pub mod windows;

use egl::EglImport;

pub struct RenderImport {
    // The EGL import machinery is Windows-only: macOS imports through
    // native CGL (cgl.rs) and needs no EGL objects at all.
    #[cfg(target_os = "windows")]
    #[allow(dead_code)]
    egl: EglImport,
    #[cfg(target_os = "windows")]
    gl: egl::Gles2,
    #[cfg(target_os = "windows")]
    d3d11_api: Option<windows::D3d11Api>,
    /// The media-dedicated shared EGL context — made current on the
    /// player thread around the conversion blit. Never current anywhere
    /// else, so the single-thread currency rule is satisfied by the
    /// conversion lock.
    #[cfg(target_os = "windows")]
    media_context: egl::EGLContext,
    #[cfg(target_os = "windows")]
    egl_display: egl::EGLDisplay,
    #[cfg(target_os = "windows")]
    make_current: unsafe extern "C" fn(
        egl::EGLDisplay,
        egl::EGLSurface,
        egl::EGLSurface,
        egl::EGLContext,
    ) -> u32,
    /// Compiled NV12→RGB conversion program (lazily built on first
    /// frame — GL object creation must happen on a thread where the
    /// GL context is current, which construction cannot guarantee).
    program: std::cell::Cell<u32>,
    y_loc: std::cell::Cell<i32>,
    uv_loc: std::cell::Cell<i32>,
    #[cfg(target_os = "macos")]
    ysize_loc: std::cell::Cell<i32>,
    #[cfg(target_os = "macos")]
    uvsize_loc: std::cell::Cell<i32>,
    #[cfg(target_os = "macos")]
    coeffs_loc: std::cell::Cell<i32>,
    #[cfg(target_os = "macos")]
    vao: std::cell::Cell<u32>,
    /// The media-dedicated CGL context (macOS) — made current on the
    /// player thread at frame entry. Never current anywhere else, so
    /// the single-thread currency rule is trivially satisfied.
    #[cfg(target_os = "macos")]
    cgl_context: *mut std::ffi::c_void,
    /// Texture ids awaiting deletion, queued by dropping frames.
    /// Drained at frame entry where the context is current — see
    /// ImportedBuffer.
    destruction_queue: std::sync::Arc<std::sync::Mutex<Vec<u32>>>,
}

impl RenderImport {
    /// Probe the platform and construct the renderer — or return
    /// `None` (CPU fallback) when any precondition fails. Every probe
    /// outcome is logged: on first-light runs these lines ARE the
    /// verdicts the sequencing documents ask for.
    pub fn new(app_gl_context: Box<dyn PlayerGLContext>) -> Option<RenderImport> {
        // Platform plugin probe — if the decoder side can't produce
        // native-memory frames there is nothing to import.
        #[cfg(target_os = "windows")]
        let plugin_ok = windows::d3d11_plugin_present();
        #[cfg(target_os = "macos")]
        let plugin_ok = macos::videotoolbox_present();
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let plugin_ok = false;

        eprintln!("[video-import] probe: platform decode plugin present: {plugin_ok}");

        #[cfg(target_os = "macos")]
        {
            return Self::new_macos(app_gl_context, plugin_ok);
        }

        #[cfg(target_os = "windows")]
        {
            return Self::new_windows(app_gl_context, plugin_ok);
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let _ = app_gl_context;
            let _ = plugin_ok;
            None
        }
    }

    /// macOS construction. Requires a CGL context handle (the
    /// media-dedicated sharegroup context the shell creates) and
    /// VideoToolbox. Activation is gated on SERVO_MEDIA_IMPORT=1 —
    /// without it the probe runs and logs but construction returns
    /// None, preserving the CPU path exactly.
    #[cfg(target_os = "macos")]
    fn new_macos(app_gl_context: Box<dyn PlayerGLContext>, plugin_ok: bool) -> Option<RenderImport> {
        let cgl_context = match app_gl_context.get_gl_context() {
            GlContext::Cgl(handle) => handle as *mut std::ffi::c_void,
            other => {
                eprintln!(
                    "[video-import] probe: no CGL context provided ({other:?}) — \
                     shell plumbing missing; CPU path"
                );
                return None;
            },
        };

        // NOTE: GstCoreVideoMetaAPI type registration is LAZY — it does
        // not exist until vtdec decodes its first frame (first-light
        // harness evidence). Construction therefore cannot gate on it:
        // the probe here would always read false, since the renderer
        // is constructed before frames flow. Per-frame extraction
        // handles absence cleanly instead (extract_frame resolves the
        // type per call and returns None when unregistered — and by
        // the time any sample exists, vtdec has already registered it).
        // Activation is default-ON (zero-copy production hardening
        // verdict, feather#594): every failure mode degrades per-frame
        // to the CPU mapping path, so enabling by default carries no
        // regression surface. SERVO_MEDIA_IMPORT=0 is the kill-switch
        // for A/B verification and field diagnosis.
        // sec-audit-windows-d3d11 mitigation: the Windows RenderImport
        // path ships default-OFF (FFI ABI crash + VRAM leak findings);
        // hardware decode falls back to the proven CPU NV12 path until
        // the real fixes land. SERVO_MEDIA_IMPORT=1 re-enables for
        // development verification; other platforms keep the default.
        let enabled = std::env::var("SERVO_MEDIA_IMPORT")
            .map(|v| v != "0")
            .unwrap_or(!cfg!(target_os = "windows"));
        eprintln!(
            "[video-import] probe: cgl-context: true | vtdec: {plugin_ok} | \
             enabled: {enabled}"
        );

        if !enabled {
            return None;
        }
        if !plugin_ok {
            eprintln!("[video-import] activation requested but vtdec missing — CPU path");
            return None;
        }

        // Software-renderer opt-out: the Apple Software Renderer (no
        // GPU — VMs, headless) converts IOSurface imports through the
        // glgProcessPixels async path, which is where the SIGSEGV
        // crash class lives; the CPU-copy fallback costs nothing on a
        // GPU-less machine anyway since there is no copy to avoid.
        // Hardware macs keep zero-copy.
        //
        // The probe result is process-invariant, so it is computed once
        // and cached: the first RenderImport construction necessarily
        // precedes any conversion blit (no instance exists yet), which
        // makes the one uncached probe trivially race-free, and every
        // later construction then touches no GL at all. Before this
        // caching, every constructor made the media-dedicated context
        // current on the script thread *without* holding
        // CONVERSION_LOCK — on multi-video pages the construction of
        // player N+1 raced the conversion blits of player N, putting
        // one CGL context current on two threads simultaneously, which
        // corrupts the driver state and crashes inside the probe
        // (the RenderImport::new construction-time death class).
        if !Self::macos_zero_copy_probe(cgl_context) {
            return None;
        }

        eprintln!("[video-import] ACTIVATED: zero-copy IOSurface import path live");
        Some(RenderImport {
            program: std::cell::Cell::new(0),
            y_loc: std::cell::Cell::new(-1),
            uv_loc: std::cell::Cell::new(-1),
            ysize_loc: std::cell::Cell::new(-1),
            uvsize_loc: std::cell::Cell::new(-1),
            coeffs_loc: std::cell::Cell::new(-1),
            vao: std::cell::Cell::new(0),
            cgl_context,
            destruction_queue: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
        })
    }

    /// The process-invariant software-renderer probe, computed at most
    /// once per process. Returns true when zero-copy IOSurface import
    /// may activate. See the construction comment for why the result
    /// is cached: re-probing per player put the shared CGL context
    /// current on the script thread concurrently with conversion
    /// blits on player threads — a single-thread currency violation.
    #[cfg(target_os = "macos")]
    fn macos_zero_copy_probe(cgl_context: *mut std::ffi::c_void) -> bool {
        static PROBE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *PROBE.get_or_init(|| {
            let _conversion_guard = CONVERSION_LOCK.lock().unwrap();
            unsafe {
                if cgl::CGLSetCurrentContext(cgl_context) != 0 {
                    eprintln!(
                        "[video-import] probe: CGLSetCurrentContext failed — CPU path"
                    );
                    return false;
                }
                let renderer_ptr = cgl::glGetString(cgl::GL_RENDERER);
                cgl::CGLSetCurrentContext(std::ptr::null_mut());
                if renderer_ptr.is_null() {
                    // No renderer string even though the context was
                    // made current — the query path itself is broken.
                    // Sweep-023 evidence: exactly this silent-pass
                    // signature (zero-copy ACTIVATED with no renderer
                    // log line) on the GPU-less VM where the import
                    // path is uniformly fatal. Fail safe: an
                    // uninspectable renderer takes the CPU path —
                    // on real hardware a successfully-current context
                    // answers glGetString, so hardware macs are
                    // unaffected.
                    eprintln!(
                        "[video-import] probe: glGetString(GL_RENDERER) null —                          uninspectable renderer, zero-copy disabled, CPU path"
                    );
                    return false;
                }
                let renderer = std::ffi::CStr::from_ptr(renderer_ptr).to_string_lossy().to_string();
                eprintln!("[video-import] probe: GL renderer: {renderer}");
                if renderer.contains("Software") {
                    eprintln!("[video-import] software renderer — zero-copy disabled, CPU path (no GPU copy to avoid anyway)");
                    return false;
                }
                true
            }
        })
    }

    /// Windows construction. Requires EGL handles; activation gated
    /// on SERVO_MEDIA_IMPORT=1 plus the d3d11 accessor resolution,
    /// which is itself a first-light validation item.
    #[cfg(target_os = "windows")]
    fn new_windows(
        app_gl_context: Box<dyn PlayerGLContext>,
        plugin_ok: bool,
    ) -> Option<RenderImport> {
        let (media_context, egl_display) = match (
            app_gl_context.get_gl_context(),
            app_gl_context.get_native_display(),
        ) {
            (GlContext::Egl(ctx), NativeDisplay::Egl(display)) => {
                (ctx as egl::EGLContext, display as egl::EGLDisplay)
            },
            _ => {
                eprintln!("[video-import] probe: app GL context is not EGL — zero-copy unavailable");
                return None;
            },
        };

        // Windows zero-copy ships default-OFF (build7 hardware-crash hotfix:
        // deterministic libGLESv2.dll access violation on real drivers). The
        // lifetime fix candidates land behind SERVO_MEDIA_IMPORT=1 opt-in for
        // hardware verification before the default flips back on.
        let enabled = std::env::var("SERVO_MEDIA_IMPORT")
            .map(|v| v != "0")
            .unwrap_or(false);
        if !enabled {
            eprintln!("[video-import] probe: egl-display: true | d3d11-plugin: {plugin_ok} | disabled-via-env — CPU path");
            return None;
        }

        // Resolution chain — each step's verdict is logged because
        // these lines ARE the windows first-light evidence. Everything
        // resolves through mozangle's egl::get_proc_address: the same
        // ANGLE library surfman loaded, which is the only correct
        // source of EGL entry points on this platform. The EGL verdicts
        // intentionally run BEFORE the plugin gate: decoder registration
        // is hardware-conditional, so on machines without d3d11 decode
        // the plugin probe alone would hide whether the ANGLE side of
        // the chain is viable — the extension verdict is hardware-
        // independent and is the more portable first-light fact.
        unsafe extern "C" fn angle_get_proc_address(
            name: *const std::ffi::c_char,
        ) -> *mut std::ffi::c_void {
            let name = unsafe { std::ffi::CStr::from_ptr(name) }.to_string_lossy();
            mozangle::egl::get_proc_address(&name) as *mut std::ffi::c_void
        }

        let egl_import = unsafe { EglImport::new(egl_display, angle_get_proc_address) };
        let egl_import = match egl_import {
            Some(e) => e,
            None => {
                eprintln!("[video-import] verdict: EGL import entry points unresolvable — CPU path");
                return None;
            },
        };
        eprintln!(
            "[video-import] verdict: egl-import: true | d3d-texture-client-buffer-ext: {} | iosurface-ext: {}",
            egl_import.supports_d3d11(), egl_import.supports_iosurface()
        );
        if !egl_import.supports_d3d11() {
            eprintln!("[video-import] verdict: EGL_ANGLE_d3d_texture_client_buffer absent — zero-copy impossible on this ANGLE build, CPU path");
            return None;
        }

        let gl = unsafe { egl::Gles2::new(angle_get_proc_address) };
        let gl = match gl {
            Some(g) => g,
            None => {
                eprintln!("[video-import] verdict: GLES2 entry points unresolvable — CPU path");
                return None;
            },
        };

        let d3d11_api = unsafe { windows::D3d11Api::resolve() };
        match &d3d11_api {
            Some(_) => eprintln!("[video-import] verdict: d3d11 nt-handle accessor resolved"),
            None => eprintln!("[video-import] verdict: d3d11 nt-handle accessor UNRESOLVED — extraction will fail per-frame (cpu fallback)"),
        }

        // eglMakeCurrent — the player-thread currency switch. Without
        // this the conversion blit would run with NO context current
        // (the main context belongs to the compositor thread) and every
        // GL call would be undefined. Surfaceless: ANGLE exposes
        // EGL_KHR_surfaceless_context universally, and pbuffer creation
        // here would be pure ceremony.
        type EglMakeCurrentFn = unsafe extern "C" fn(
            egl::EGLDisplay,
            egl::EGLSurface,
            egl::EGLSurface,
            egl::EGLContext,
        ) -> u32;
        let make_current_ptr = unsafe {
            angle_get_proc_address(b"eglMakeCurrent\0".as_ptr() as *const _)
        };
        if make_current_ptr.is_null() {
            eprintln!("[video-import] verdict: eglMakeCurrent unresolvable — CPU path");
            return None;
        }
        let make_current: EglMakeCurrentFn =
            unsafe { std::mem::transmute(make_current_ptr) };

        if !plugin_ok {
            eprintln!("[video-import] verdict: d3d11 decoder elements unregistered (hardware-conditional — no GPU decode on this machine) — CPU path");
            return None;
        }

        eprintln!("[video-import] ACTIVATED: windows zero-copy import path live");
        Some(RenderImport {
            egl: egl_import,
            gl,
            d3d11_api,
            media_context,
            egl_display,
            make_current,
            program: std::cell::Cell::new(0),
            y_loc: std::cell::Cell::new(-1),
            uv_loc: std::cell::Cell::new(-1),
            destruction_queue: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
        })
    }
}

/// Compile the conversion program. Runs on the calling thread — must
/// have the EGL context current. Returns (program, y_loc, uv_loc) or
/// None on any compile/link failure.
unsafe fn build_program(gl: &egl::Gles2) -> Option<(u32, i32, i32)> {
    unsafe fn compile(
        gl: &egl::Gles2,
        kind: u32,
        source: &str,
    ) -> Option<u32> {
        let shader = (gl.create_shader)(kind);
        let ptr = source.as_ptr() as *const i8;
        let len = source.len() as i32;
        (gl.shader_source)(shader, 1, &ptr, &len);
        (gl.compile_shader)(shader);
        // Shader compile status checking is deliberately minimal in
        // this first implementation — a failed compile produces a
        // link failure below, which IS checked.
        Some(shader)
    }

    let vert = compile(gl, egl::GL_VERTEX_SHADER, egl::NV12_VERT)?;
    let frag = compile(gl, egl::GL_FRAGMENT_SHADER, egl::NV12_FRAG)?;
    let program = (gl.create_program)();
    (gl.attach_shader)(program, vert);
    (gl.attach_shader)(program, frag);
    (gl.link_program)(program);
    let y_loc = (gl.get_uniform_location)(program, b"ytex\0".as_ptr() as *const _);
    let uv_loc = (gl.get_uniform_location)(program, b"uvtex\0".as_ptr() as *const _);
    if y_loc < 0 || uv_loc < 0 {
        return None;
    }
    Some((program, y_loc, uv_loc))
}

impl RenderImport {
    /// Import both NV12 planes and convert to a single RGBA texture
    /// through the shader blit. The output texture id is what WebRender
    /// consumes; everything else (imports, source textures, fbo) is
    /// scoped to this call except the output texture, which ownership
    /// passes to the returned VideoFrame.
    ///
    /// SAFETY: the calling thread must have the application's EGL
    /// context current — this is the player frame callback contract
    /// (same thread the media pipeline delivers samples on, where the
    /// renderer was configured with the shared context).
    #[cfg(target_os = "windows")]
    unsafe fn convert_nv12_frame<F>(
        &self,
        frame: &F,
        _is_d3d11: bool,
        #[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
        sample: gstreamer::Sample,
    ) -> Option<VideoFrame>
    where
        F: NativeFrame,
    {
        let gl = &self.gl;
        let width = frame.width() as i32;
        let height = frame.height() as i32;

        // Device-identity verification (first frame only): the same-device
        // injection is the correctness backbone — if the frame texture is
        // NOT on ANGLE's device, the import crosses devices and real drivers
        // misbehave where WARP tolerates. ID3D11DeviceChild::GetDevice is
        // vtable index 3 (IUnknown 0-2, then GetDevice); the returned device
        // carries a reference that must be released (IUnknown::Release,
        // vtable index 2).
        static DEVICE_CHECKED: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        if !DEVICE_CHECKED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            unsafe {
                let tex = frame.native_handle() as *mut *mut usize;
                if !tex.is_null() {
                    let vtable = *tex;
                    let get_device: unsafe extern "system" fn(
                        *mut std::ffi::c_void,
                        *mut *mut std::ffi::c_void,
                    ) = std::mem::transmute(*vtable.add(3));
                    let mut dev: *mut std::ffi::c_void = std::ptr::null_mut();
                    get_device(tex as *mut std::ffi::c_void, &mut dev);
                    let angle_dev = self.egl.query_angle_d3d11_device();
                    eprintln!(
                        "[video-import] DEVICE-CHECK: frame-device={:p} angle-device={:?} same={}",
                        dev,
                        angle_dev,
                        Some(dev) == angle_dev
                    );
                    if !dev.is_null() {
                        let release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32 =
                            std::mem::transmute(*(*(dev as *mut *mut usize)).add(2));
                        release(dev);
                    }
                }
            }
        }
        // Cheap honest validation: caps claiming zero/negative extent
        // can only be a negotiation bug; importing them would either
        // no-op or read incoherently.
        if width <= 0 || height <= 0 {
            return None;
        }

        // Per-plane import. IOSurface: EGL_IOSURFACE_PLANE_ANGLE per
        // plane. D3D11: the shared NT handle imports the whole texture
        // and plane separation is intrinsic to the format conversion
        // shader path in ANGLE — the exact attribs differ and are the
        // platform delta this method parameterizes.
        let buffer_type = if frame.is_d3d11() {
            egl::EGL_D3D_TEXTURE_ANGLE
        } else {
            egl::EGL_IOSURFACE_ANGLE
        };
        let _ = buffer_type;

        let mut imports = Vec::new();
        #[cfg(target_os = "windows")]
        let mut images = Vec::new();
        let mut plane_textures = [0u32; 2];

        unsafe { (gl.gen_textures)(2, plane_textures.as_mut_ptr()) };

        for plane in 0..2u32 {
            if frame.is_d3d11() {
                // eglCreateImage path (P0-3 correct shape): NV12 planes
                // import as separate single-plane images. ANGLE REQUIRES
                // EGL_D3D11_TEXTURE_PLANE_ANGLE for non-RGBA formats
                // (Renderer11::getD3DTextureInfo rejects without) and
                // the array slice selects which decoder-pool texture
                // slice this frame actually is.
                let attribs: Vec<egl::EGLAttrib> = vec![
                    egl::EGL_D3D11_TEXTURE_PLANE_ANGLE as egl::EGLAttrib,
                    plane as egl::EGLAttrib,
                    egl::EGL_D3D11_TEXTURE_ARRAY_SLICE_ANGLE as egl::EGLAttrib,
                    frame.subresource_index() as egl::EGLAttrib,
                    egl::EGL_NONE as egl::EGLAttrib,
                ];
                let image = unsafe {
                    self.egl
                        .import_image(frame.native_handle() as egl::EGLClientBuffer, &attribs)
                };
                if image.is_none() {
                    let err = unsafe { (gl.get_error)() };
                    eprintln!(
                        "[video-import] STAGE-FAIL import plane={} slice={} w={} h={} glerr=0x{:x} — eglCreateImage rejected the d3d11 texture",
                        plane, frame.subresource_index(), width, height, err
                    );
                    unsafe { (gl.delete_textures)(2, plane_textures.as_ptr()) };
                    return None;
                }
                let image = image.unwrap();
                let texture = plane_textures[plane as usize];
                unsafe {
                    (gl.bind_texture)(egl::GL_TEXTURE_2D, texture);
                    (gl.tex_parameteri)(egl::GL_TEXTURE_2D, egl::GL_TEXTURE_MIN_FILTER, egl::GL_LINEAR);
                    (gl.tex_parameteri)(egl::GL_TEXTURE_2D, egl::GL_TEXTURE_MAG_FILTER, egl::GL_LINEAR);
                    (gl.tex_parameteri)(egl::GL_TEXTURE_2D, egl::GL_TEXTURE_WRAP_S, egl::GL_CLAMP_TO_EDGE);
                    (gl.tex_parameteri)(egl::GL_TEXTURE_2D, egl::GL_TEXTURE_WRAP_T, egl::GL_CLAMP_TO_EDGE);
                    (gl.egl_image_target_texture)(egl::GL_TEXTURE_2D, image.raw());
                }
                #[cfg(target_os = "windows")]
                images.push(image);
                #[cfg(not(target_os = "windows"))]
                drop(image);
            } else {
                let attribs: Vec<egl::EGLAttrib> = vec![
                    egl::EGL_WIDTH as egl::EGLAttrib,
                    width as egl::EGLAttrib,
                    egl::EGL_HEIGHT as egl::EGLAttrib,
                    height as egl::EGLAttrib,
                    egl::EGL_IOSURFACE_PLANE_ANGLE as egl::EGLAttrib,
                    plane as egl::EGLAttrib,
                    egl::EGL_TEXTURE_TYPE_ANGLE as egl::EGLAttrib,
                    egl::EGL_TEXTURE_RECTANGLE_ANGLE as egl::EGLAttrib,
                    egl::EGL_NONE as egl::EGLAttrib,
                ];
                let import = unsafe {
                    self.egl.import(
                        egl::EGL_IOSURFACE_ANGLE,
                        frame.native_handle() as egl::EGLClientBuffer,
                        &attribs,
                    )
                }?;
                let texture = plane_textures[plane as usize];
                unsafe {
                    (gl.bind_texture)(egl::GL_TEXTURE_RECTANGLE_ANGLE_GL, texture);
                    (gl.tex_parameteri)(egl::GL_TEXTURE_RECTANGLE_ANGLE_GL, egl::GL_TEXTURE_MIN_FILTER, egl::GL_LINEAR);
                    (gl.tex_parameteri)(egl::GL_TEXTURE_RECTANGLE_ANGLE_GL, egl::GL_TEXTURE_MAG_FILTER, egl::GL_LINEAR);
                    (gl.tex_parameteri)(egl::GL_TEXTURE_RECTANGLE_ANGLE_GL, egl::GL_TEXTURE_WRAP_S, egl::GL_CLAMP_TO_EDGE);
                    (gl.tex_parameteri)(egl::GL_TEXTURE_RECTANGLE_ANGLE_GL, egl::GL_TEXTURE_WRAP_T, egl::GL_CLAMP_TO_EDGE);
                }
                if !unsafe { import.bind_to_texture() } {
                    return None;
                }
                imports.push(import);
            }
        }

        // Output RGBA texture + framebuffer.
        let mut out_texture = 0u32;
        let mut fbo = 0u32;
        unsafe {
            (gl.gen_textures)(1, &mut out_texture);
            (gl.bind_texture)(egl::GL_TEXTURE_2D, out_texture);
            (gl.tex_parameteri)(egl::GL_TEXTURE_2D, egl::GL_TEXTURE_MIN_FILTER, egl::GL_LINEAR);
            (gl.tex_parameteri)(egl::GL_TEXTURE_2D, egl::GL_TEXTURE_MAG_FILTER, egl::GL_LINEAR);
            (gl.tex_parameteri)(egl::GL_TEXTURE_2D, egl::GL_TEXTURE_WRAP_S, egl::GL_CLAMP_TO_EDGE);
            (gl.tex_parameteri)(egl::GL_TEXTURE_2D, egl::GL_TEXTURE_WRAP_T, egl::GL_CLAMP_TO_EDGE);
            (gl.tex_image_2d)(
                egl::GL_TEXTURE_2D,
                0,
                egl::GL_RGBA as i32,
                width,
                height,
                0,
                egl::GL_RGBA,
                egl::GL_UNSIGNED_BYTE,
                std::ptr::null(),
            );

            (gl.gen_framebuffers)(1, &mut fbo);
            (gl.bind_framebuffer)(egl::GL_FRAMEBUFFER, fbo);
            (gl.framebuffer_texture_2d)(
                egl::GL_FRAMEBUFFER,
                egl::GL_COLOR_ATTACHMENT0,
                egl::GL_TEXTURE_2D,
                out_texture,
                0,
            );

            (gl.viewport)(0, 0, width, height);
            (gl.use_program)(self.program.get());

            // bind both planes and draw the fullscreen triangle
            (gl.active_texture)(egl::GL_TEXTURE0);
            let target0 = if frame.is_d3d11() {
                egl::GL_TEXTURE_2D
            } else {
                egl::GL_TEXTURE_RECTANGLE_ANGLE_GL
            };
            (gl.bind_texture)(target0, plane_textures[0]);
            (gl.uniform1i)(self.y_loc.get(), 0);

            (gl.active_texture)(egl::GL_TEXTURE0 + 1);
            (gl.bind_texture)(target0, plane_textures[1]);
            (gl.uniform1i)(self.uv_loc.get(), 1);

            (gl.draw_arrays)(egl::GL_TRIANGLES, 0, 3);

            // Completion guarantee before teardown: glFlush only queues
            // the blit — teardown of the plane textures and the later
            // sample release must not race the GPU's read of the source
            // texture. glFinish blocks until the conversion has actually
            // executed, closing the async window entirely. Cost is nil at
            // frame rate: this thread has no other work while it waits.
            (gl.finish)();
            let blit_err = (gl.get_error)();
            if blit_err != 0 {
                eprintln!(
                    "[video-import] STAGE-FAIL blit w={} h={} slice0 glerr=0x{:x} — conversion itself erroring on real driver",
                    width, height, blit_err
                );
                (gl.bind_framebuffer)(egl::GL_FRAMEBUFFER, 0);
                (gl.delete_framebuffers)(1, &fbo);
                (gl.delete_textures)(2, plane_textures.as_ptr());
                (gl.delete_textures)(1, &out_texture);
                return None;
            }

            // teardown: framebuffer and source plane textures are
            // per-frame; the output texture survives in the frame.
            (gl.bind_framebuffer)(egl::GL_FRAMEBUFFER, 0);
            (gl.delete_framebuffers)(1, &fbo);
            (gl.delete_textures)(2, plane_textures.as_ptr());

            // Flush before handoff — same cross-context consistency
            // requirement as the macOS path: conversion commands sit in
            // this context's queue until a flush boundary, and WebRender
            // samples the output texture from the main context. NOTE:
            // this is not a completion guarantee — the decoder can still
            // recycle the source texture while the GPU reads it mid-blit
            // (sub-ms window). The proper sync is the keyed mutex,
            // deferred to RTX first-light where tearing is assessable.
            (gl.flush)();
        }

        VideoFrame::new(
            width,
            height,
            std::sync::Arc::new(ImportedBuffer {
                texture: out_texture,
                width,
                height,
                #[cfg(target_os = "windows")]
                sample: Some(sample),
                #[cfg(target_os = "windows")]
                images,
                imports,
                destruction_queue: self.destruction_queue.clone(),
            }),
        )
    }
}

/// Platform-neutral view of an extracted native frame — the small
/// delta between the D3D11 and IOSurface front-ends.
#[cfg(target_os = "windows")]
trait NativeFrame {
    fn native_handle(&self) -> *mut std::ffi::c_void;
    fn width(&self) -> u32;
    fn height(&self) -> u32;
    fn is_d3d11(&self) -> bool;
    /// DXGI texture-array slice the frame occupies (d3d11 frames are
    /// slices of decoder-pool arrays; zero for single textures).
    fn subresource_index(&self) -> u32 {
        0
    }
}

#[cfg(target_os = "windows")]
impl NativeFrame for windows::D3d11Frame {
    fn native_handle(&self) -> *mut std::ffi::c_void {
        self.nt_handle
    }
    fn width(&self) -> u32 {
        self.width
    }
    fn height(&self) -> u32 {
        self.height
    }
    fn is_d3d11(&self) -> bool {
        true
    }
    fn subresource_index(&self) -> u32 {
        self.subresource_index
    }
}

#[cfg(target_os = "macos")]
unsafe fn build_program_cgl() -> Option<(u32, i32, i32, i32, i32, i32)> {
    unsafe fn compile(kind: u32, source: &str) -> Option<u32> {
        let shader = unsafe { cgl::glCreateShader(kind) };
        let ptr = source.as_ptr() as *const i8;
        let len = source.len() as i32;
        unsafe {
            cgl::glShaderSource(shader, 1, &ptr, &len);
            cgl::glCompileShader(shader);
        }
        Some(shader)
    }

    let vert = unsafe { compile(cgl::GL_VERTEX_SHADER, cgl::NV12_VERT)? };
    let frag = unsafe { compile(cgl::GL_FRAGMENT_SHADER, cgl::NV12_FRAG)? };
    let program = unsafe { cgl::glCreateProgram() };
    unsafe {
        cgl::glAttachShader(program, vert);
        cgl::glAttachShader(program, frag);
        cgl::glLinkProgram(program);
    }
    let y_loc = unsafe { cgl::glGetUniformLocation(program, b"ytex\0".as_ptr() as *const i8) };
    let uv_loc = unsafe { cgl::glGetUniformLocation(program, b"uvtex\0".as_ptr() as *const i8) };
    let ysize_loc = unsafe { cgl::glGetUniformLocation(program, b"ysize\0".as_ptr() as *const i8) };
    let uvsize_loc = unsafe { cgl::glGetUniformLocation(program, b"uvsize\0".as_ptr() as *const i8) };
    let coeffs_loc = unsafe { cgl::glGetUniformLocation(program, b"coeffs\0".as_ptr() as *const i8) };
    if y_loc < 0 || uv_loc < 0 || ysize_loc < 0 || uvsize_loc < 0 || coeffs_loc < 0 {
        return None;
    }
    Some((program, y_loc, uv_loc, ysize_loc, uvsize_loc, coeffs_loc))
}

#[cfg(target_os = "macos")]
impl RenderImport {
    /// Import both NV12 planes through CGLTexImageIOSurface2D and
    /// convert to a single RGBA texture — the macOS-native zero-copy
    /// path. SAFETY: the calling thread must have the surfman CGL
    /// context current (the player frame callback contract).
    unsafe fn convert_frame_cgl(&self, frame: &macos::IOSurfaceFrame) -> Option<VideoFrame> {
        // Drain the destruction queue first — the context was just
        // made current at frame entry, so this is the correct place
        // for GL object teardown.
        {
            let mut queue = self.destruction_queue.lock().unwrap();
            if !queue.is_empty() {
                if std::env::var("SERVO_MEDIA_IMPORT_DEBUG").is_ok() {
                    eprintln!("[video-import] draining {} textures: {:?}", queue.len(), queue);
                }
                unsafe { cgl::glDeleteTextures(queue.len() as i32, queue.as_ptr()) };
                queue.clear();
            }
        }

        if self.program.get() == 0 {
            let (program, y_loc, uv_loc, ysize_loc, uvsize_loc, coeffs_loc) =
                unsafe { build_program_cgl() }?;
            self.program.set(program);
            self.y_loc.set(y_loc);
            self.uv_loc.set(uv_loc);
            self.ysize_loc.set(ysize_loc);
            self.uvsize_loc.set(uvsize_loc);
            self.coeffs_loc.set(coeffs_loc);
        }

        let width = frame.width as i32;
        let height = frame.height as i32;
        let mut plane_textures = [0u32; 2];
        unsafe { cgl::glGenTextures(2, plane_textures.as_mut_ptr()) };

        // plane 0: full-res luma; plane 1: half-res interleaved chroma
        let plane_dims = [(width, height), (width / 2, height / 2)];
        for plane in 0..2u32 {
            let texture = plane_textures[plane as usize];
            let (pw, ph) = plane_dims[plane as usize];
            unsafe {
                cgl::glBindTexture(cgl::GL_TEXTURE_RECTANGLE_ARB, texture);
                cgl::glTexParameteri(cgl::GL_TEXTURE_RECTANGLE_ARB, cgl::GL_TEXTURE_MIN_FILTER, cgl::GL_LINEAR);
                cgl::glTexParameteri(cgl::GL_TEXTURE_RECTANGLE_ARB, cgl::GL_TEXTURE_MAG_FILTER, cgl::GL_LINEAR);
                cgl::glTexParameteri(cgl::GL_TEXTURE_RECTANGLE_ARB, cgl::GL_TEXTURE_WRAP_S, cgl::GL_CLAMP_TO_EDGE);
                cgl::glTexParameteri(cgl::GL_TEXTURE_RECTANGLE_ARB, cgl::GL_TEXTURE_WRAP_T, cgl::GL_CLAMP_TO_EDGE);
            }
            if !unsafe { cgl::import_plane(frame.iosurface, plane, pw, ph) } {
                unsafe { cgl::glDeleteTextures(2, plane_textures.as_ptr()) };
                return None;
            }
        }

        let mut out_texture = 0u32;
        let mut fbo = 0u32;
        unsafe {
            cgl::glGenTextures(1, &mut out_texture);
            cgl::glBindTexture(cgl::GL_TEXTURE_2D, out_texture);
            cgl::glTexParameteri(cgl::GL_TEXTURE_2D, cgl::GL_TEXTURE_MIN_FILTER, cgl::GL_LINEAR);
            cgl::glTexParameteri(cgl::GL_TEXTURE_2D, cgl::GL_TEXTURE_MAG_FILTER, cgl::GL_LINEAR);
            cgl::glTexParameteri(cgl::GL_TEXTURE_2D, cgl::GL_TEXTURE_WRAP_S, cgl::GL_CLAMP_TO_EDGE);
            cgl::glTexParameteri(cgl::GL_TEXTURE_2D, cgl::GL_TEXTURE_WRAP_T, cgl::GL_CLAMP_TO_EDGE);
            cgl::glTexImage2D(
                cgl::GL_TEXTURE_2D,
                0,
                cgl::GL_RGBA as i32,
                width,
                height,
                0,
                cgl::GL_RGBA,
                cgl::GL_UNSIGNED_BYTE,
                std::ptr::null(),
            );

            cgl::glGenFramebuffers(1, &mut fbo);
            cgl::glBindFramebuffer(cgl::GL_FRAMEBUFFER, fbo);
            cgl::glFramebufferTexture2D(
                cgl::GL_FRAMEBUFFER,
                cgl::GL_COLOR_ATTACHMENT0,
                cgl::GL_TEXTURE_2D,
                out_texture,
                0,
            );

            cgl::glViewport(0, 0, width, height);
            cgl::glUseProgram(self.program.get());

            cgl::glActiveTexture(cgl::GL_TEXTURE0);
            cgl::glBindTexture(cgl::GL_TEXTURE_RECTANGLE_ARB, plane_textures[0]);
            cgl::glUniform1i(self.y_loc.get(), 0);
            cgl::glUniform2f(self.ysize_loc.get(), width as f32, height as f32);

            cgl::glActiveTexture(cgl::GL_TEXTURE0 + 1);
            cgl::glBindTexture(cgl::GL_TEXTURE_RECTANGLE_ARB, plane_textures[1]);
            cgl::glUniform1i(self.uv_loc.get(), 1);
            cgl::glUniform2f(
                self.uvsize_loc.get(),
                (width / 2) as f32,
                (height / 2) as f32,
            );

            // Color matrix parsed from the caps colorimetry at
            // extraction time (see macos.rs); the width heuristic
            // remains only as the unknown-caps fallback.
            let (cr_r, cr_g, cb_g, cb_b) = frame.coeffs;
            cgl::glUniform4f(self.coeffs_loc.get(), cr_r, cr_g, cb_g, cb_b);

            // Core-profile GL requires a bound vertex array object for
            // drawing — without one glDrawArrays is GL_INVALID_OPERATION
            // and nothing renders (first-light harness evidence: the
            // blit silently no-ops and the output texture is undefined).
            // Created lazily beside the program.
            if self.vao.get() == 0 {
                let mut vao = 0u32;
                cgl::glGenVertexArrays(1, &mut vao);
                self.vao.set(vao);
            }
            cgl::glBindVertexArray(self.vao.get());
            cgl::glDrawArrays(cgl::GL_TRIANGLES, 0, 3);
            cgl::glBindVertexArray(0);

            cgl::glBindFramebuffer(cgl::GL_FRAMEBUFFER, 0);
            cgl::glDeleteFramebuffers(1, &fbo);
            cgl::glDeleteTextures(2, plane_textures.as_ptr());

            // Flush before handoff: the conversion commands sit in this
            // context's command queue until then, and sharegroup object
            // consistency across contexts is only defined at flush
            // boundaries — WebRender sampling the output texture in the
            // main context without this flush is a cross-context race
            // (tearing/stale frames in production; invisible in the
            // harness because in-process readback serializes execution).
            cgl::glFlush();
        }

        // Retain the backing surface for the composited frame's
        // lifetime — see the ImportedBuffer field comment. Retention
        // happens only after successful conversion so failure paths
        // have nothing to release.
        unsafe { CFRetain(frame.iosurface) };
        VideoFrame::new(
            width,
            height,
            std::sync::Arc::new(ImportedBuffer {
                texture: out_texture,
                width,
                height,
                iosurface: frame.iosurface,
                imports: Vec::new(),
                destruction_queue: self.destruction_queue.clone(),
            }),
        )
    }
}

#[cfg(target_os = "macos")]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRetain(cf: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    fn CFRelease(cf: *mut std::ffi::c_void);
}

/// A converted frame: owns the output texture plus everything whose
/// lifetime the texture depends on. The EGL imports must be released
/// only after the compositor is done with the texture — in practice
/// they live and die with this buffer, which the video frame holds.
struct ImportedBuffer {
    texture: u32,
    width: i32,
    height: i32,
    /// Windows zero-copy lifetime anchor (P0-2): the sample owns the
    /// GstD3D11Memory and thus the decoder's texture. ANGLE's import
    /// blit is asynchronous -- dropping the sample with the conversion
    /// call lets the decoder overwrite the texture while the GPU is
    /// still reading it. The sample therefore lives until the frame
    /// itself drops (which is necessarily after the compositor has
    /// consumed or discarded the texture). Dropping a gst mini-object
    /// is thread-agnostic refcounting, so Drop placement is sound.
    #[cfg(target_os = "windows")]
    sample: Option<gstreamer::Sample>,
    /// Windows imported EGLImages must be destroyed BEFORE the sample
    /// releases the underlying texture, and EGL object destruction is
    /// thread-safe per spec -- so unlike GL textures they can be torn
    /// down directly in Drop.
    #[cfg(target_os = "windows")]
    images: Vec<egl::ImportedImage>,
    /// macOS: the backing IOSurface, CFRetained at conversion time.
    /// The GL driver's texture upload is asynchronous (crash evidence:
    /// SIGSEGV inside libGLImage pixel processing on a dispatch worker
    /// — the surface released with the gst sample while the driver was
    /// still reading it), so the surface must outlive the texture, not
    /// the sample. CFRelease is thread-agnostic, so releasing it in
    /// Drop is sound; ordering vs texture deletion is irrelevant
    /// because the texture cannot be sampled after the frame drops.
    #[cfg(target_os = "macos")]
    iosurface: *mut std::ffi::c_void,
    // Held for lifetime management — dropping them unbinds/destroys
    // the EGL pbuffers. EGL object destruction is thread-safe per the
    // EGL 1.5 spec (unlike GL calls), so destroying imports on
    // whatever thread drops the frame is sound.
    #[allow(dead_code)]
    imports: Vec<egl::ImportedSurface>,
    /// Texture destruction must happen with the media context current
    /// — but frames drop on arbitrary threads (compositor teardown,
    /// player shutdown). GL texture deletion is NOT thread-agnostic,
    /// so destruction is deferred: the texture id is queued here and
    /// the renderer drains the queue at the next frame entry, where
    /// the context is known-current. Frames dropping after the last
    /// frame leak their texture into context teardown, which is
    /// correct — the context dying reclaims everything.
    destruction_queue: std::sync::Arc<std::sync::Mutex<Vec<u32>>>,
}

// Soundness: the raw IOSurface pointer is only ever CFReleased (never
// dereferenced) and CFRelease is thread-agnostic; the texture id is a
// plain integer. The EGL imports field documents the same discipline.
unsafe impl Send for ImportedBuffer {}
unsafe impl Sync for ImportedBuffer {}

impl Drop for ImportedBuffer {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        if !self.iosurface.is_null() {
            unsafe { CFRelease(self.iosurface) };
        }
        // Windows zero-copy teardown order (P0-2): the EGLImages must
        // die before the sample releases the decoder texture they wrap.
        // ImportedImage::drop calls eglDestroyImage (thread-safe per EGL
        // 1.5). Field drop order alone would not guarantee this because
        // `sample` is declared before `images` -- hence the explicit
        // clear here, before the struct fields drop.
        #[cfg(target_os = "windows")]
        self.images.clear();
        if self.texture != 0 {
            if std::env::var("SERVO_MEDIA_IMPORT_DEBUG").is_ok() {
                eprintln!("[video-import] frame drop: queuing texture {}", self.texture);
            }
            self.destruction_queue.lock().unwrap().push(self.texture);
        }
    }
}

impl malloc_size_of::MallocSizeOf for ImportedBuffer {
    fn size_of(&self, _ops: &mut malloc_size_of::MallocSizeOfOps) -> usize {
        0
    }
}

impl servo_media_player::video::Buffer for ImportedBuffer {
    fn to_vec(&self) -> Option<servo_media_player::video::VideoFrameData> {
        Some(servo_media_player::video::VideoFrameData::Texture(self.texture))
    }
}

// The media-dedicated CGL context handle is a raw pointer, but the
// usage contract is sound: the context is only ever made current on
// the player thread (at frame entry), and GL object lifetime is tied
// to frames flowing through that same thread. EGL-side fields are
// already covered by the impls in egl.rs.
unsafe impl Send for RenderImport {}
unsafe impl Sync for RenderImport {}

impl RenderImport {
    /// ANGLE's own ID3D11Device pointer — the same-device injection
    /// token (P0-3). The decoder must allocate output textures on THIS
    /// device or ANGLE's import validation rejects them outright
    /// ("Texture's device does not match"), so the device is handed to
    /// gstreamer through the gst.d3d11.device.handle context before
    /// the decoder opens its own.
    #[cfg(target_os = "windows")]
    pub fn angle_d3d11_device(&self) -> Option<*mut std::ffi::c_void> {
        unsafe { self.egl.query_angle_d3d11_device() }
    }

    /// The runtime-resolved d3d11 accessor table — the player needs it
    /// to package the device as a GstD3D11Device for context injection.
    #[cfg(target_os = "windows")]
    pub fn d3d11_api(&self) -> Option<&windows::D3d11Api> {
        self.d3d11_api.as_ref()
    }
}

impl Render for RenderImport {
    fn is_gl(&self) -> bool {
        true
    }

    fn build_frame(&self, sample: gstreamer::Sample) -> Option<VideoFrame> {
        #[cfg(target_os = "macos")]
        {
            // Serialization must be acquired BEFORE the currency
            // switch: a GL context may be current on only one thread
            // at a time, so the lock has to cover the currency change
            // itself, not just the GL work after it.
            let _conversion_guard = CONVERSION_LOCK.lock().unwrap();
            // Currency: the media-dedicated context must be current on
            // THIS thread before any GL work. It is never current
            // anywhere else, so setting it cannot contend with the
            // compositor's use of the main context.
            unsafe {
                cgl::CGLSetCurrentContext(self.cgl_context);
            }
            // The vacate below must run on every path: extraction failure
            // (common — unregistered meta API or non-vtdec formats) previously
            // early-returned via `?` with the context still current on this
            // gst callback thread, violating single-thread currency for the
            // next conversion on any other thread.
            let frame = unsafe { macos::extract_frame(&sample) };
            let out = frame.and_then(|frame| unsafe { self.convert_frame_cgl(&frame) });
            // Vacate the context before releasing the lock — the same
            // discipline the Windows path follows. A GL context may be
            // current on only one thread at a time, and the driver's
            // asynchronous pixel processing outlives the conversion:
            // leaving the context permanently current on a gst
            // callback thread while the next conversion (possibly a
            // different pipeline's thread) claims it is a threading
            // violation whose async window matches the libGLImage
            // crash signature exactly.
            unsafe {
                cgl::CGLSetCurrentContext(std::ptr::null_mut());
            }
            return out;
        }

        #[cfg(target_os = "windows")]
        {
            // Currency: the media-dedicated context must be current on
            // Drain deferred texture destruction while the media context
            // is known-current on this thread (audit: the queue was
            // never drained on windows, leaking every output texture).
            {
                let mut queue = self.destruction_queue.lock().unwrap();
                if !queue.is_empty() {
                    for tex in queue.drain(..) {
                        unsafe { (self.gl.delete_textures)(1, &tex) };
                    }
                }
            }
            // THIS thread before any GL work — same rule as macOS. The
            // lock serializes players since the one context can be
            // current on only one thread at a time.
            let _conversion_guard = CONVERSION_LOCK.lock().unwrap();
            let api = self.d3d11_api.as_ref()?;
            let frame = unsafe { windows::extract_frame_with_api(&sample, api) }?;
            let made = unsafe {
                (self.make_current)(
                    self.egl_display,
                    egl::EGL_NO_SURFACE,
                    egl::EGL_NO_SURFACE,
                    self.media_context,
                )
            };
            if made != 1 {
                eprintln!("[video-import] eglMakeCurrent failed on player thread — frame cpu-fallback");
                return None;
            }
            // Lazily compile the conversion program AFTER currency —
            // GL object creation with no current context is the audit's
            // ordering fatal (the compiled program would belong to
            // whatever random context state, or fail outright).
            if self.program.get() == 0 {
                let (program, y_loc, uv_loc) = unsafe { build_program(&self.gl) }?;
                self.program.set(program);
                self.y_loc.set(y_loc);
                self.uv_loc.set(uv_loc);
            }
            let out = unsafe { self.convert_nv12_frame(&frame, true, sample) };
            unsafe {
                (self.make_current)(
                    self.egl_display,
                    egl::EGL_NO_SURFACE,
                    egl::EGL_NO_SURFACE,
                    std::ptr::null_mut(),
                );
            }
            static CONVERT_LOGGED: std::sync::atomic::AtomicUsize =
                std::sync::atomic::AtomicUsize::new(0);
            let state = if out.is_some() { 1usize } else { 2usize };
            let prev = CONVERT_LOGGED.swap(state, std::sync::atomic::Ordering::Relaxed);
            if prev != state {
                if state == 1 {
                    eprintln!("[video-import] PATH: conversion blit OK — ZERO-COPY FRAMES FLOWING to webrender");
                } else {
                    eprintln!("[video-import] PATH: conversion blit FAILED — frame cpu-fallback (import or GL error)");
                }
            }
            return out;
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let _ = sample;
            None
        }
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
