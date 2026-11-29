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
