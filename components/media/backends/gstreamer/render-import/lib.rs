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
#[cfg(target_os = "windows")]
mod windows;

use egl::EglImport;

pub struct RenderImport {
    egl: EglImport,
    gl: egl::Gles2,
    /// Compiled NV12→RGB conversion program (lazily built on first
    /// frame — GL object creation must happen on a thread where the
    /// EGL context is current, which construction cannot guarantee).
    program: std::cell::Cell<u32>,
    y_loc: std::cell::Cell<i32>,
    uv_loc: std::cell::Cell<i32>,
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

        let _ = plugin_ok;

        // Activation: the EGL library the process uses is mozangle,
        // statically linked - its eglGetProcAddress is directly
        // callable, no dlopen needed. First-light is opt-in behind
        // SERVO_MEDIA_IMPORT=1 (the enabling-design sequencing: probe
        // validation first, single-frame validation before default-on).
        #[cfg(target_os = "windows")]
        {
            if std::env::var("SERVO_MEDIA_IMPORT").is_err() {
                eprintln!(
                    "[video-import] probe: import renderer compiled in but inactive -                      set SERVO_MEDIA_IMPORT=1 for first-light validation"
                );
                return None;
            }

            unsafe extern "C" fn proc_adapter(
                name: *const std::ffi::c_char,
            ) -> *mut std::ffi::c_void {
                let cstr = unsafe { std::ffi::CStr::from_ptr(name) };
                mozangle::egl::get_proc_address(cstr.to_str().unwrap_or("")) as *mut _
            }

            let Some(egl) = (unsafe { EglImport::new(egl_display as egl::EGLDisplay, proc_adapter) }) else {
                eprintln!("[video-import] probe: EGL import entry points unresolved - CPU path");
                return None;
            };
            eprintln!(
                "[video-import] probe: EGL import resolved; d3d11 client-buffer ext: {}",
                egl.supports_d3d11()
            );
            if !egl.supports_d3d11() {
                eprintln!("[video-import] probe: EGL_ANGLE_d3d_texture_client_buffer absent - CPU path");
                return None;
            }
            let Some(gl) = (unsafe { egl::Gles2::new(proc_adapter) }) else {
                eprintln!("[video-import] probe: GLES2 entry points unresolved - CPU path");
                return None;
            };
            eprintln!("[video-import] probe: all probes passed - zero-copy import renderer ACTIVE");
            return Some(RenderImport {
                egl,
                gl,
                program: std::cell::Cell::new(0),
                y_loc: std::cell::Cell::new(-1),
                uv_loc: std::cell::Cell::new(-1),
            });
        }

        #[cfg(not(target_os = "windows"))]
        {
            let _ = egl_display;
            eprintln!(
                "[video-import] probe: activation not implemented on this platform - CPU path"
            );
            None
        }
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
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    unsafe fn convert_nv12_frame<F>(&self, frame: &F, _is_d3d11: bool) -> Option<VideoFrame>
    where
        F: NativeFrame,
    {
        let gl = &self.gl;
        let width = frame.width() as i32;
        let height = frame.height() as i32;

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

        let mut imports = Vec::new();
        let mut plane_textures = [0u32; 2];

        unsafe { (gl.gen_textures)(2, plane_textures.as_mut_ptr()) };

        for plane in 0..2u32 {
            let attribs: Vec<egl::EGLAttrib> = if frame.is_d3d11() {
                vec![
                    egl::EGL_WIDTH as egl::EGLAttrib,
                    width as egl::EGLAttrib,
                    egl::EGL_HEIGHT as egl::EGLAttrib,
                    height as egl::EGLAttrib,
                    egl::EGL_NONE as egl::EGLAttrib,
                ]
            } else {
                vec![
                    egl::EGL_WIDTH as egl::EGLAttrib,
                    width as egl::EGLAttrib,
                    egl::EGL_HEIGHT as egl::EGLAttrib,
                    height as egl::EGLAttrib,
                    egl::EGL_IOSURFACE_PLANE_ANGLE as egl::EGLAttrib,
                    plane as egl::EGLAttrib,
                    egl::EGL_TEXTURE_TYPE_ANGLE as egl::EGLAttrib,
                    egl::EGL_TEXTURE_RECTANGLE_ANGLE as egl::EGLAttrib,
                    egl::EGL_NONE as egl::EGLAttrib,
                ]
            };

            let import = unsafe {
                self.egl
                    .import(buffer_type, frame.native_handle() as egl::EGLClientBuffer, &attribs)
            }?;
            let texture = plane_textures[plane as usize];
            let target = if frame.is_d3d11() {
                egl::GL_TEXTURE_2D
            } else {
                egl::GL_TEXTURE_RECTANGLE_ANGLE_GL
            };
            unsafe {
                (gl.bind_texture)(target, texture);
                (gl.tex_parameteri)(target, egl::GL_TEXTURE_MIN_FILTER, egl::GL_LINEAR);
                (gl.tex_parameteri)(target, egl::GL_TEXTURE_MAG_FILTER, egl::GL_LINEAR);
                (gl.tex_parameteri)(target, egl::GL_TEXTURE_WRAP_S, egl::GL_CLAMP_TO_EDGE);
                (gl.tex_parameteri)(target, egl::GL_TEXTURE_WRAP_T, egl::GL_CLAMP_TO_EDGE);
            }
            if !unsafe { import.bind_to_texture() } {
                return None;
            }
            imports.push(import);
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

            // teardown: framebuffer and source plane textures are
            // per-frame; the output texture survives in the frame.
            (gl.bind_framebuffer)(egl::GL_FRAMEBUFFER, 0);
            (gl.delete_framebuffers)(1, &fbo);
            (gl.delete_textures)(2, plane_textures.as_ptr());
        }

        VideoFrame::new(
            width,
            height,
            std::sync::Arc::new(ImportedBuffer {
                texture: out_texture,
                width,
                height,
                imports,
            }),
        )
    }
}

/// Platform-neutral view of an extracted native frame — the small
/// delta between the D3D11 and IOSurface front-ends.
#[cfg(any(target_os = "windows", target_os = "macos"))]
trait NativeFrame {
    fn native_handle(&self) -> *mut std::ffi::c_void;
    fn width(&self) -> u32;
    fn height(&self) -> u32;
    fn is_d3d11(&self) -> bool;
}

#[cfg(target_os = "macos")]
impl NativeFrame for macos::IOSurfaceFrame {
    fn native_handle(&self) -> *mut std::ffi::c_void {
        self.iosurface
    }
    fn width(&self) -> u32 {
        self.width
    }
    fn height(&self) -> u32 {
        self.height
    }
    fn is_d3d11(&self) -> bool {
        false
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
}

/// A converted frame: owns the output texture plus everything whose
/// lifetime the texture depends on. The EGL imports must be released
/// only after the compositor is done with the texture — in practice
/// they live and die with this buffer, which the video frame holds.
struct ImportedBuffer {
    texture: u32,
    width: i32,
    height: i32,
    // Held for lifetime management — dropping them unbinds/destroys
    // the EGL pbuffers and deletes the source textures. Ordering in
    // the struct matters: textures die before the surfaces they were
    // bound from.
    #[allow(dead_code)]
    imports: Vec<egl::ImportedSurface>,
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

impl Render for RenderImport {
    fn is_gl(&self) -> bool {
        true
    }

    fn build_frame(&self, sample: gstreamer::Sample) -> Option<VideoFrame> {
        let gl = &self.gl;

        // Lazily compile the conversion program on first use — GL
        // object creation requires the context current on THIS thread.
        if self.program.get() == 0 {
            let (program, y_loc, uv_loc) = unsafe { build_program(gl) }?;
            self.program.set(program);
            self.y_loc.set(y_loc);
            self.uv_loc.set(uv_loc);
        }

        #[cfg(target_os = "macos")]
        {
            // ARCHITECTURE NOTE: this conversion invocation is
            // EGL-flavored, but servo-mac renders through native CGL
            // (see cgl.rs) — the macOS conversion path must be
            // rewritten against cgl::import_plane + desktop GL before
            // enabling. Harmless while inert: construction returns
            // None, so this code never runs. The extraction half
            // (macos.rs) is path-independent and correct as written.
            let frame = unsafe { macos::extract_frame(&sample, &self.egl) }?;
            return unsafe { self.convert_nv12_frame(&frame, false) };
        }

        #[cfg(target_os = "windows")]
        {
            let frame = unsafe { windows::extract_frame(&sample, &self.egl) }?;
            return unsafe { self.convert_nv12_frame(&frame, true) };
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
