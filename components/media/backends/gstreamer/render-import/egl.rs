/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! EGL client-buffer import machinery shared by the Windows (D3D11) and
//! macOS (IOSurface) video render front-ends.
//!
//! Both platforms converge on the same flow (see
//! feather/docs/video-compositing-study.md addenda 6-8):
//!
//! 1. the decoder produces frames in a native shareable surface
//!    (ID3D11Texture2D with shared NT handle / IOSurface-backed
//!    CVPixelBuffer);
//! 2. the surface is imported into the application's ANGLE EGL context
//!    with `eglCreatePbufferFromClientBuffer`
//!    (`EGL_ANGLE_d3d_texture_client_buffer` /
//!    `EGL_ANGLE_iosurface_client_buffer` — both verified present in
//!    the mozangle tree servo ships);
//! 3. the resulting EGL pbuffer is bound to a GLES texture with
//!    `eglBindTexImage`, and the texture id is handed to WebRender as
//!    an external image via `VideoFrameData::Texture`.
//!
//! All EGL entry points are resolved dynamically with
//! `eglGetProcAddress` against the display the application already
//! uses, so this crate has no link-time EGL dependency — important
//! because surfman/ANGLE own the actual EGL library on every platform.

#![allow(non_snake_case)]

use std::ffi::{CStr, c_char, c_void};

pub type EGLDisplay = *mut c_void;
pub type EGLContext = *mut c_void;
pub type EGLSurface = *mut c_void;
pub type EGLClientBuffer = *mut c_void;
pub type EGLBoolean = u32;
pub type EGLInt = i32;
pub type EGLAttrib = isize;

pub const EGL_NONE: EGLInt = 0x3038;
pub const EGL_TRUE: EGLBoolean = 1;
pub const EGL_NO_SURFACE: EGLSurface = std::ptr::null_mut();

/// `EGL_ANGLE_d3d_texture_client_buffer`
pub const EGL_D3D_TEXTURE_ANGLE: EGLInt = 0x33A3;
/// eglCreateImage target for ID3D11Texture2D client buffers
/// (`EGL_ANGLE_d3d_texture_client_buffer` — distinct from the pbuffer
/// buffer-type enum above; values from the mozangle eglext_angle.h).
pub const EGL_D3D11_TEXTURE_ANGLE_IMAGE: EGLInt = 0x3484;
/// NV12/P010 plane selector, required by ANGLE for YUV formats
/// (Renderer11::getD3DTextureInfo rejects YUV imports without it).
pub const EGL_D3D11_TEXTURE_PLANE_ANGLE: EGLInt = 0x3492;
/// Texture-array slice selector — d3d11h264dec on NVIDIA decodes into
/// Texture2DArray slices; zero is correct for single-texture decode.
pub const EGL_D3D11_TEXTURE_ARRAY_SLICE_ANGLE: EGLInt = 0x3493;
/// eglQueryDeviceAttribEXT attribute yielding ANGLE's ID3D11Device —
/// the same-device injection token (sec-audit-windows-d3d11 P0-3).
pub const EGL_D3D11_DEVICE_ANGLE: EGLInt = 0x33A1;
/// eglQueryDisplayAttribEXT attribute yielding the EGLDeviceEXT.
pub const EGL_DEVICE_EXT: EGLInt = 0x322C;
pub const EGL_NO_CONTEXT: EGLContext = std::ptr::null_mut();
pub type EGLImage = *mut c_void;
pub const EGL_NO_IMAGE: EGLImage = std::ptr::null_mut();
/// `EGL_ANGLE_iosurface_client_buffer`
pub const EGL_IOSURFACE_ANGLE: EGLInt = 0x3454;
pub const EGL_IOSURFACE_PLANE_ANGLE: EGLInt = 0x345A;
pub const EGL_TEXTURE_RECTANGLE_ANGLE: EGLInt = 0x345B;
pub const EGL_TEXTURE_TYPE_ANGLE: EGLInt = 0x345C;
pub const EGL_WIDTH: EGLInt = 0x3057;
pub const EGL_HEIGHT: EGLInt = 0x3056;

type EglGetProcAddress = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type EglCreatePbufferFromClientBuffer = unsafe extern "C" fn(
    EGLDisplay,
    EGLInt,
    EGLClientBuffer,
    *const EGLAttrib,
) -> EGLSurface;
type EglBindTexImage = unsafe extern "C" fn(EGLDisplay, EGLSurface, EGLInt) -> EGLBoolean;
type EglReleaseTexImage = unsafe extern "C" fn(EGLDisplay, EGLSurface, EGLInt) -> EGLBoolean;
type EglDestroySurface = unsafe extern "C" fn(EGLDisplay, EGLSurface) -> EGLBoolean;
type EglQueryString = unsafe extern "C" fn(EGLDisplay, EGLInt) -> *const c_char;
type EglCreateImage = unsafe extern "C" fn(
    EGLDisplay,
    EGLContext,
    EGLInt,
    EGLClientBuffer,
    *const EGLAttrib,
) -> EGLImage;
type EglDestroyImage = unsafe extern "C" fn(EGLDisplay, EGLImage) -> EGLBoolean;
type EglQueryDisplayAttribExt =
    unsafe extern "C" fn(EGLDisplay, EGLInt, *mut EGLAttrib) -> EGLBoolean;
type EglQueryDeviceAttribExt =
    unsafe extern "C" fn(*mut c_void, EGLInt, *mut EGLAttrib) -> EGLBoolean;

const EGL_EXTENSIONS: EGLInt = 0x3055;
const EGL_BACK_BUFFER: EGLInt = 0x3084;

/// Dynamically-resolved EGL import entry points for one display.
///
/// Construction fails (returns `None`) unless every required entry
/// point resolves — callers treat that as "zero-copy unavailable,
/// use the CPU path", which is the correct graceful degradation on
/// any driver/ANGLE build lacking the client-buffer extensions.
pub struct EglImport {
    display: EGLDisplay,
    create_pbuffer: EglCreatePbufferFromClientBuffer,
    bind_tex_image: EglBindTexImage,
    release_tex_image: EglReleaseTexImage,
    destroy_surface: EglDestroySurface,
    create_image: EglCreateImage,
    destroy_image: EglDestroyImage,
    query_display_attrib: EglQueryDisplayAttribExt,
    query_device_attrib: EglQueryDeviceAttribExt,
    has_d3d11: bool,
    has_iosurface: bool,
}

impl EglImport {
    /// Resolve the import entry points for `display`.
    ///
    /// `egl_get_proc_address` is supplied by the caller because the
    /// symbol lives in whichever EGL library surfman loaded — the
    /// platform front-end obtains it from the same library handle
    /// rather than linking EGL itself.
    pub unsafe fn new(
        display: EGLDisplay,
        egl_get_proc_address: EglGetProcAddress,
    ) -> Option<EglImport> {
        unsafe fn resolve<T>(
            egl_get_proc_address: EglGetProcAddress,
            name: &str,
        ) -> Option<T> {
            let cname = format!("{name}\0");
            let ptr = egl_get_proc_address(cname.as_ptr() as *const c_char);
            if ptr.is_null() {
                return None;
            }
            Some(std::mem::transmute_copy(&ptr))
        }

        let query_string: EglQueryString =
            resolve(egl_get_proc_address, "eglQueryString")?;
        let extensions = {
            let raw = query_string(display, EGL_EXTENSIONS);
            if raw.is_null() {
                return None;
            }
            CStr::from_ptr(raw).to_string_lossy().into_owned()
        };
        let has_extension = |ext: &str| extensions.split(' ').any(|e| e == ext);

        // The import entry points themselves are core EGL 1.5, but
        // ANGLE exposes everything through eglGetProcAddress uniformly,
        // so resolve them all the same way.
        Some(EglImport {
            display,
            create_pbuffer: resolve(egl_get_proc_address, "eglCreatePbufferFromClientBuffer")?,
            bind_tex_image: resolve(egl_get_proc_address, "eglBindTexImage")?,
            release_tex_image: resolve(egl_get_proc_address, "eglReleaseTexImage")?,
            destroy_surface: resolve(egl_get_proc_address, "eglDestroySurface")?,
            create_image: resolve(egl_get_proc_address, "eglCreateImageKHR")
                .or_else(|| resolve(egl_get_proc_address, "eglCreateImage"))?,
            destroy_image: resolve(egl_get_proc_address, "eglDestroyImageKHR")
                .or_else(|| resolve(egl_get_proc_address, "eglDestroyImage"))?,
            query_display_attrib: resolve(egl_get_proc_address, "eglQueryDisplayAttribEXT")?,
            query_device_attrib: resolve(egl_get_proc_address, "eglQueryDeviceAttribEXT")?,
            has_d3d11: has_extension("EGL_ANGLE_d3d_texture_client_buffer"),
            has_iosurface: has_extension("EGL_ANGLE_iosurface_client_buffer"),
        })
    }

    pub fn supports_d3d11(&self) -> bool {
        self.has_d3d11
    }

    pub fn supports_iosurface(&self) -> bool {
        self.has_iosurface
    }

    /// Import a native surface as an EGL pbuffer. `buffer_type` is
    /// `EGL_D3D_TEXTURE_ANGLE` or `EGL_IOSURFACE_ANGLE`; `attribs` is a
    /// null-terminated attribute list (dimensions, plane index, ...).
    ///
    /// The caller is responsible for the synchronization contract of
    /// the native surface (keyed-mutex acquire on D3D11, nothing on
    /// IOSurface — Metal timeline ordering handles it).
    /// Import a native D3D11 texture as an EGLImage (the eglCreateImage
    /// path — distinct from the legacy pbuffer import above). ANGLE
    /// validates same-device at creation: the texture MUST be allocated
    /// on ANGLE's own ID3D11Device (Renderer11::getD3DTextureInfo:
    /// "Texture's device does not match"), which is what the same-device
    /// injection arranges upstream in the decoder.
    pub unsafe fn import_image(
        &self,
        client_buffer: EGLClientBuffer,
        attribs: &[EGLAttrib],
    ) -> Option<ImportedImage> {
        let image = unsafe {
            (self.create_image)(
                self.display,
                EGL_NO_CONTEXT,
                EGL_D3D11_TEXTURE_ANGLE_IMAGE,
                client_buffer,
                attribs.as_ptr(),
            )
        };
        if image.is_null() {
            return None;
        }
        Some(ImportedImage {
            image,
            display: self.display,
            destroy_image: self.destroy_image,
        })
    }

    /// Query ANGLE's underlying ID3D11Device pointer — the token for
    /// the same-device injection (P0-3): handed to gstreamer through
    /// gst_d3d11_device_new_wrapped so the decoder allocates its output
    /// textures on ANGLE's own device, satisfying the import validator
    /// and making producer/consumer ordering a command-queue guarantee.
    pub unsafe fn query_angle_d3d11_device(&self) -> Option<*mut c_void> {
        let mut device_ext: EGLAttrib = 0;
        if unsafe { (self.query_display_attrib)(self.display, EGL_DEVICE_EXT, &mut device_ext) } != EGL_TRUE
            || device_ext == 0
        {
            return None;
        }
        let mut d3d_device: EGLAttrib = 0;
        if unsafe {
            (self.query_device_attrib)(device_ext as *mut c_void, EGL_D3D11_DEVICE_ANGLE, &mut d3d_device)
        } != EGL_TRUE || d3d_device == 0
        {
            return None;
        }
        Some(d3d_device as *mut c_void)
    }

    pub unsafe fn import(
        &self,
        buffer_type: EGLInt,
        client_buffer: EGLClientBuffer,
        attribs: &[EGLAttrib],
    ) -> Option<ImportedSurface> {
        let surface =
            unsafe { (self.create_pbuffer)(self.display, buffer_type, client_buffer, attribs.as_ptr()) };
        if surface.is_null() {
            return None;
        }
        Some(ImportedSurface {
            surface,
            display: self.display,
            bind_tex_image: self.bind_tex_image,
            release_tex_image: self.release_tex_image,
            destroy_surface: self.destroy_surface,
        })
    }
}

/// One imported native surface. Owns the EGL pbuffer; dropping it
/// releases the EGL reference (the underlying native surface lifetime
/// is the caller's — the video frame must outlive compositor use).
pub struct ImportedSurface {
    surface: EGLSurface,
    display: EGLDisplay,
    bind_tex_image: EglBindTexImage,
    release_tex_image: EglReleaseTexImage,
    destroy_surface: EglDestroySurface,
}

// EGL is explicitly thread-safe: all objects may be used from any
// thread, with the implementation serializing as needed (EGL 1.5
// spec §3.2 — "All EGL functions are thread-safe"). The renderer is
// moved across player pipeline threads, so the raw display/surface
// pointers must not propagate auto-trait negativity.
unsafe impl Send for EglImport {}
unsafe impl Sync for EglImport {}
unsafe impl Send for ImportedSurface {}
unsafe impl Sync for ImportedSurface {}

impl ImportedSurface {
    /// Bind the imported pbuffer to the currently-bound GLES texture
    /// (GL_TEXTURE_2D or GL_TEXTURE_RECTANGLE_ANGLE depending on the
    /// import type). Returns false if the bind fails.
    pub unsafe fn bind_to_texture(&self) -> bool {
        unsafe { (self.bind_tex_image)(self.display, self.surface, EGL_BACK_BUFFER) == EGL_TRUE }
    }

    /// Unbind — required before the texture can be redefined or the
    /// surface destroyed.
    pub unsafe fn release_from_texture(&self) {
        unsafe {
            (self.release_tex_image)(self.display, self.surface, EGL_BACK_BUFFER);
        }
    }
}

impl Drop for ImportedSurface {
    fn drop(&mut self) {
        unsafe {
            (self.destroy_surface)(self.display, self.surface);
        }
    }
}

/// One imported EGLImage. Lifetime contract: the image keeps ANGLE's
/// reference to the native texture alive; the FRAME (gst sample) must
/// additionally be retained by the caller because the decoder recycles
/// its texture memory regardless of EGL references (P0-2).
pub struct ImportedImage {
    image: EGLImage,
    display: EGLDisplay,
    destroy_image: EglDestroyImage,
}

unsafe impl Send for ImportedImage {}
unsafe impl Sync for ImportedImage {}

impl ImportedImage {
    /// Raw EGLImage handle for glEGLImageTargetTexture2DOES.
    pub fn raw(&self) -> EGLImage {
        self.image
    }
}

impl Drop for ImportedImage {
    fn drop(&mut self) {
        unsafe {
            (self.destroy_image)(self.display, self.image);
        }
    }
}


// ---------------------------------------------------------------------------
// GLES2 conversion-blit machinery
//
// The downstream video path (media_frame_renderer FrameHolder) is
// single-texture oriented — one texture id per frame. NV12 imports are
// per-plane, so the renderer converts in-context with a fullscreen-triangle
// YUV→RGB shader into an RGBA texture. This is one GPU blit per frame,
// the same cost class as gst-gl's glupload conversion on Linux — and far
// cheaper than the CPU path it replaces.
// ---------------------------------------------------------------------------

type GlGenTextures = unsafe extern "C" fn(i32, *mut u32);
type GlDeleteTextures = unsafe extern "C" fn(i32, *const u32);
type GlBindTexture = unsafe extern "C" fn(u32, u32);
type GlTexParameteri = unsafe extern "C" fn(u32, u32, i32);
type GlTexImage2D = unsafe extern "C" fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
type GlCreateShader = unsafe extern "C" fn(u32) -> u32;
type GlShaderSource = unsafe extern "C" fn(u32, i32, *const *const c_char, *const i32);
type GlCompileShader = unsafe extern "C" fn(u32);
type GlCreateProgram = unsafe extern "C" fn() -> u32;
type GlAttachShader = unsafe extern "C" fn(u32, u32);
type GlLinkProgram = unsafe extern "C" fn(u32);
type GlUseProgram = unsafe extern "C" fn(u32);
type GlGetUniformLocation = unsafe extern "C" fn(u32, *const c_char) -> i32;
type GlUniform1i = unsafe extern "C" fn(i32, i32);
type GlGenFramebuffers = unsafe extern "C" fn(i32, *mut u32);
type GlDeleteFramebuffers = unsafe extern "C" fn(i32, *const u32);
type GlBindFramebuffer = unsafe extern "C" fn(u32, u32);
type GlFramebufferTexture2D = unsafe extern "C" fn(u32, u32, u32, u32, i32);
type GlDrawArrays = unsafe extern "C" fn(u32, i32, i32);
type GlViewport = unsafe extern "C" fn(i32, i32, i32, i32);
type GlActiveTexture = unsafe extern "C" fn(u32);
type GlEnableVertexAttribArray = unsafe extern "C" fn(u32);
type GlVertexAttribPointer = unsafe extern "C" fn(u32, i32, u32, u32, i32, *const c_void);
type GlGetError = unsafe extern "C" fn() -> u32;
type GlFlush = unsafe extern "C" fn();
type GlFinish = unsafe extern "C" fn();
type GlEGLImageTargetTexture2DOES = unsafe extern "C" fn(u32, *mut c_void);

pub const GL_TEXTURE_2D: u32 = 0x0DE1;
pub const GL_TEXTURE_RECTANGLE_ANGLE_GL: u32 = 0x84F5;
pub const GL_RGBA: u32 = 0x1908;
pub const GL_UNSIGNED_BYTE: u32 = 0x1401;
pub const GL_FRAMEBUFFER: u32 = 0x8D40;
pub const GL_COLOR_ATTACHMENT0: u32 = 0x8CE0;
pub const GL_TRIANGLES: u32 = 0x0004;
pub const GL_FLOAT: u32 = 0x1406;
pub const GL_TEXTURE0: u32 = 0x84C0;
pub const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
pub const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
pub const GL_TEXTURE_WRAP_S: u32 = 0x2802;
pub const GL_TEXTURE_WRAP_T: u32 = 0x2803;
pub const GL_LINEAR: i32 = 0x2601;
pub const GL_CLAMP_TO_EDGE: i32 = 0x812F;
pub const GL_VERTEX_SHADER: u32 = 0x8B31;
pub const GL_FRAGMENT_SHADER: u32 = 0x8B30;

/// Dynamically-resolved GLES2 entry points for the conversion blit,
/// resolved through the same eglGetProcAddress as the EGL import
/// functions — ANGLE exports all GLES2 symbols there.
pub struct Gles2 {
    pub gen_textures: GlGenTextures,
    pub delete_textures: GlDeleteTextures,
    pub bind_texture: GlBindTexture,
    pub tex_parameteri: GlTexParameteri,
    pub tex_image_2d: GlTexImage2D,
    pub create_shader: GlCreateShader,
    pub shader_source: GlShaderSource,
    pub compile_shader: GlCompileShader,
    pub create_program: GlCreateProgram,
    pub attach_shader: GlAttachShader,
    pub link_program: GlLinkProgram,
    pub use_program: GlUseProgram,
    pub get_uniform_location: GlGetUniformLocation,
    pub uniform1i: GlUniform1i,
    pub gen_framebuffers: GlGenFramebuffers,
    pub delete_framebuffers: GlDeleteFramebuffers,
    pub bind_framebuffer: GlBindFramebuffer,
    pub framebuffer_texture_2d: GlFramebufferTexture2D,
    pub draw_arrays: GlDrawArrays,
    pub viewport: GlViewport,
    pub active_texture: GlActiveTexture,
    pub enable_vertex_attrib_array: GlEnableVertexAttribArray,
    pub vertex_attrib_pointer: GlVertexAttribPointer,
    pub get_error: GlGetError,
    pub flush: GlFlush,
    pub finish: GlFinish,
    pub egl_image_target_texture: GlEGLImageTargetTexture2DOES,
}

impl Gles2 {
    /// Resolve all entry points; None if any is missing (means the
    /// context is not really GLES2-capable — treat as zero-copy
    /// unavailable).
    pub unsafe fn new(egl_get_proc_address: EglGetProcAddress) -> Option<Gles2> {
        unsafe fn r<T>(f: EglGetProcAddress, name: &str) -> Option<T> {
            let cname = format!("{name}\0");
            let ptr = f(cname.as_ptr() as *const c_char);
            if ptr.is_null() {
                return None;
            }
            Some(std::mem::transmute_copy(&ptr))
        }
        Some(Gles2 {
            gen_textures: r(egl_get_proc_address, "glGenTextures")?,
            delete_textures: r(egl_get_proc_address, "glDeleteTextures")?,
            bind_texture: r(egl_get_proc_address, "glBindTexture")?,
            tex_parameteri: r(egl_get_proc_address, "glTexParameteri")?,
            tex_image_2d: r(egl_get_proc_address, "glTexImage2D")?,
            create_shader: r(egl_get_proc_address, "glCreateShader")?,
            shader_source: r(egl_get_proc_address, "glShaderSource")?,
            compile_shader: r(egl_get_proc_address, "glCompileShader")?,
            create_program: r(egl_get_proc_address, "glCreateProgram")?,
            attach_shader: r(egl_get_proc_address, "glAttachShader")?,
            link_program: r(egl_get_proc_address, "glLinkProgram")?,
            use_program: r(egl_get_proc_address, "glUseProgram")?,
            get_uniform_location: r(egl_get_proc_address, "glGetUniformLocation")?,
            uniform1i: r(egl_get_proc_address, "glUniform1i")?,
            gen_framebuffers: r(egl_get_proc_address, "glGenFramebuffers")?,
            delete_framebuffers: r(egl_get_proc_address, "glDeleteFramebuffers")?,
            bind_framebuffer: r(egl_get_proc_address, "glBindFramebuffer")?,
            framebuffer_texture_2d: r(egl_get_proc_address, "glFramebufferTexture2D")?,
            draw_arrays: r(egl_get_proc_address, "glDrawArrays")?,
            viewport: r(egl_get_proc_address, "glViewport")?,
            active_texture: r(egl_get_proc_address, "glActiveTexture")?,
            enable_vertex_attrib_array: r(egl_get_proc_address, "glEnableVertexAttribArray")?,
            vertex_attrib_pointer: r(egl_get_proc_address, "glVertexAttribPointer")?,
            get_error: r(egl_get_proc_address, "glGetError")?,
            flush: r(egl_get_proc_address, "glFlush")?,
            finish: r(egl_get_proc_address, "glFinish")?,
            egl_image_target_texture: r(egl_get_proc_address, "glEGLImageTargetTexture2DOES")?,
        })
    }
}

// GLES2 entry points are thread-safe when called on the thread owning
// the current context — the renderer's contract is that conversion
// runs on the player thread with the context made current (same rule
// as every GL client in the process).
unsafe impl Send for Gles2 {}
unsafe impl Sync for Gles2 {}

/// NV12 (BT.601 limited-range — the broadcast-safe default; color
/// matrix refinement from caps metadata is a first-light polish item)
/// to RGB conversion shaders. Fullscreen triangle: no vertex buffers,
/// positions from gl_VertexID equivalents via attribute-free trick —
/// but GLES2 lacks gl_VertexID, so we use a tiny attribute trick:
/// the vertex shader derives positions from a 3-vertex draw using
/// gl_VertexID-less math via uniforms-free constants is impossible;
/// instead we bind a zero-length attribute and rely on undefined-but-
/// consistent fetch behavior being unacceptable — so the real approach
/// here: vertex positions are computed in the vertex shader from a
/// uniform-free constant array indexed by an attribute we DO feed
/// from a 3-float static client-side... GLES2 has no client memory in
/// core ANGLE — therefore simplest correct: attribute divisor-free
/// single attribute pointing at a tiny VBO-less pointer. ANGLE GLES2
/// does support vertex attrib 0 with a null buffer + constant values
/// through glVertexAttribConstant — but simpler still: hardcode a
/// constant positions array in the shader indexed by a per-vertex
/// attribute value supplied via glVertexAttrib1f immediate mode calls
/// before each vertex — not possible per-vertex within one draw call.
///
/// Pragmatic resolution used by every production implementation
/// (including Chromium's): use gl_VertexID where available (GLES3 —
/// ANGLE exposes GLES3 contexts by default in servo) and fall back is
/// unnecessary because servo requires GLES3-capable ANGLE on both
/// target platforms. These shaders are written for GLSL ES 3.00.
pub const NV12_VERT: &str = "#version 300 es
out vec2 uv;
void main() {
    // fullscreen triangle from vertex id — no attributes needed
    vec2 pos = vec2(
        float((gl_VertexID << 1) & 2),
        float(gl_VertexID & 2)
    ) * 2.0 - 1.0;
    uv = pos * 0.5 + 0.5;
    uv.y = 1.0 - uv.y; // glFramebuffer y-flip vs video top-down
    gl_Position = vec4(pos, 0.0, 1.0);
}
";

pub const NV12_FRAG: &str = "#version 300 es
precision mediump float;
in vec2 uv;
out vec4 frag;
uniform sampler2D ytex;
uniform sampler2D uvtex;
void main() {
    float y = texture(ytex, uv).r;
    vec2 cbcr = texture(uvtex, uv).rg;
    // BT.601 limited range
    y = (y - 0.0625) * 1.164;
    float cb = cbcr.r - 0.5;
    float cr = cbcr.g - 0.5;
    frag = vec4(
        y + 1.596 * cr,
        y - 0.813 * cr - 0.391 * cb,
        y + 2.018 * cb,
        1.0
    );
}
";
