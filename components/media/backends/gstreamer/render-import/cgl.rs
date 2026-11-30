/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! CGL IOSurface texture import — the correct macOS zero-copy
//! primitive, replacing the EGL client-buffer design that assumed
//! servo renders through ANGLE on macOS (it does not — surfman
//! defaults to native CGL, surfman-0.14 lib.rs:49).
//!
//! `CGLTexImageIOSurface2D` binds one IOSurface plane directly to a
//! GL texture in a CGL context — the zero-copy video path macOS has
//! shipped since 10.6. For NV12 surfaces: plane 0 is single-channel
//! luma, plane 1 is two-channel interleaved chroma. The conversion
//! blit then works exactly as in the EGL design — same shader math,
//! desktop GLSL dialect instead of GLSL ES.
//!
//! Linking: CGL and GL are system frameworks on macOS — direct
//! linking is correct here, unlike the EGL side where the library is
//! owned by surfman/ANGLE and functions must be resolved dynamically.

#![allow(non_snake_case)]

use std::ffi::c_void;

pub type CGLContextObj = *mut c_void;
pub type CGLError = i32;
pub type IOSurfaceRef = *mut c_void;

pub const GL_TEXTURE_RECTANGLE_ARB: u32 = 0x84F5;
pub const GL_RED: u32 = 0x1903;
pub const GL_RG: u32 = 0x8227;
pub const GL_UNSIGNED_BYTE: u32 = 0x1401;
pub const GL_RENDERER: u32 = 0x1F01;
pub const GL_R8: u32 = 0x8229;
pub const GL_RG8: u32 = 0x822B;

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    /// Binds `plane` of `surface` to the texture currently bound to
    /// `target` in `ctx`. For NV12: plane 0 wants internal format
    /// GL_R8/GL_RED, plane 1 GL_RG8/GL_RG — or GL_LUMINANCE/
    /// GL_LUMINANCE_ALPHA in compatibility contexts. Width/height are
    /// the PLANE dimensions (chroma plane is half-resolution).
    pub fn CGLTexImageIOSurface2D(
        ctx: CGLContextObj,
        target: u32,
        internal_format: u32,
        width: i32,
        height: i32,
        format: u32,
        ty: u32,
        surface: IOSurfaceRef,
        plane: u32,
    ) -> CGLError;

    /// The current CGL context for this thread — the player frame
    /// callback runs where the surfman context is current, so this is
    /// how the import finds its context without any plumbing through
    /// the media crate boundary.
    pub fn CGLGetCurrentContext() -> CGLContextObj;

    /// Set the current CGL context for this thread. The media
    /// renderer calls this at frame-entry with the media-dedicated
    /// context — never current anywhere else, so no contention with
    /// the compositor's use of the main context.
    pub fn CGLSetCurrentContext(ctx: CGLContextObj) -> CGLError;
}

// Desktop GL entry points used by the conversion blit. On macOS these
// link directly from the OpenGL framework — no dynamic resolution
// needed (unlike EGL/GLES, where the library is surfman-owned).
#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    pub fn glGenTextures(n: i32, textures: *mut u32);
    pub fn glDeleteTextures(n: i32, textures: *const u32);
    pub fn glGetString(name: u32) -> *const std::ffi::c_char;
    pub fn glBindTexture(target: u32, texture: u32);
    pub fn glTexParameteri(target: u32, pname: u32, param: i32);
    pub fn glTexImage2D(
        target: u32,
        level: i32,
        internal_format: i32,
        width: i32,
        height: i32,
        border: i32,
        format: u32,
        ty: u32,
        pixels: *const c_void,
    );
    pub fn glCreateShader(ty: u32) -> u32;
    pub fn glShaderSource(shader: u32, count: i32, string: *const *const i8, length: *const i32);
    pub fn glCompileShader(shader: u32);
    pub fn glCreateProgram() -> u32;
    pub fn glAttachShader(program: u32, shader: u32);
    pub fn glLinkProgram(program: u32);
    pub fn glUseProgram(program: u32);
    pub fn glGetUniformLocation(program: u32, name: *const i8) -> i32;
    pub fn glUniform1i(location: i32, v0: i32);
    pub fn glUniform2f(location: i32, v0: f32, v1: f32);
    pub fn glUniform4f(location: i32, v0: f32, v1: f32, v2: f32, v3: f32);
    pub fn glFlush();
    pub fn glGenVertexArrays(n: i32, arrays: *mut u32);
    pub fn glBindVertexArray(array: u32);
    pub fn glGenFramebuffers(n: i32, ids: *mut u32);
    pub fn glDeleteFramebuffers(n: i32, ids: *const u32);
    pub fn glBindFramebuffer(target: u32, framebuffer: u32);
    pub fn glFramebufferTexture2D(target: u32, attachment: u32, textarget: u32, texture: u32, level: i32);
    pub fn glDrawArrays(mode: u32, first: i32, count: i32);
    pub fn glViewport(x: i32, y: i32, width: i32, height: i32);
    pub fn glActiveTexture(texture: u32);
}

pub const GL_TEXTURE_2D: u32 = 0x0DE1;
pub const GL_RGBA: u32 = 0x1908;
pub const GL_FRAMEBUFFER: u32 = 0x8D40;
pub const GL_COLOR_ATTACHMENT0: u32 = 0x8CE0;
pub const GL_TRIANGLES: u32 = 0x0004;
pub const GL_TEXTURE0: u32 = 0x84C0;
pub const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
pub const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
pub const GL_TEXTURE_WRAP_S: u32 = 0x2802;
pub const GL_TEXTURE_WRAP_T: u32 = 0x2803;
pub const GL_LINEAR: i32 = 0x2601;
pub const GL_CLAMP_TO_EDGE: i32 = 0x812F;
pub const GL_VERTEX_SHADER: u32 = 0x8B31;
pub const GL_FRAGMENT_SHADER: u32 = 0x8B30;

/// Import one plane of an IOSurface into the currently-bound texture
/// of the thread's current CGL context. Returns false if there is no
/// current context (the frame callback contract violated — the caller
/// treats it as a per-frame failure and falls back) or the import
/// call itself errors.
pub unsafe fn import_plane(
    surface: IOSurfaceRef,
    plane: u32,
    width: i32,
    height: i32,
) -> bool {
    let ctx = unsafe { CGLGetCurrentContext() };
    if ctx.is_null() {
        return false;
    }
    let (internal, format) = if plane == 0 {
        (GL_R8, GL_RED)
    } else {
        (GL_RG8, GL_RG)
    };
    let err = unsafe {
        CGLTexImageIOSurface2D(
            ctx,
            GL_TEXTURE_RECTANGLE_ARB,
            internal,
            width,
            height,
            format,
            GL_UNSIGNED_BYTE,
            surface,
            plane,
        )
    };
    err == 0
}

/// NV12 conversion shaders, desktop GLSL 3.3 core dialect — same math
/// as the GLES variants in egl.rs (BT.601 limited range). macOS CGL
/// contexts in surfman are 3.2+ core profile, which supports 3.3
/// shader sources in practice (3.2 core accepts `#version 150` — the
/// version directive is set for 150, the 3.2-core GLSL version).
pub const NV12_VERT: &str = "#version 150
out vec2 uv;
void main() {
    vec2 pos = vec2(
        float((gl_VertexID << 1) & 2),
        float(gl_VertexID & 2)
    ) * 2.0 - 1.0;
    // Flip vertically: the IOSurface planes are top-row-first, but
    // WebRender samples media external images through a v-inverted
    // TexelRect. Matching the CPU upload path's orientation requires
    // the conversion output to be v-flipped relative to its input —
    // verified empirically at first light: unflipped output composited
    // upside-down while the CPU path rendered correct.
    uv = vec2(pos.x, -pos.y) * 0.5 + 0.5;
    gl_Position = vec4(pos, 0.0, 1.0);
}
";

// The conversion matrix is coefficient-uniform driven: BT.601 and
// BT.709 differ only in four coefficients, and picking wrong is a
// visible color shift on essentially all HD content (709) — the
// hardcoded-601 first version would have been incorrect at first
// light for exactly the content users watch.
//
//   coefficients        cr_r    cr_g    cb_g    cb_b
//   BT.601 limited      1.596   0.813   0.391   2.018
//   BT.709 limited      1.793   0.534   0.213   2.115
pub const NV12_FRAG: &str = "#version 150
in vec2 uv;
out vec4 frag;
uniform sampler2DRect ytex;
uniform sampler2DRect uvtex;
uniform vec2 ysize;
uniform vec2 uvsize;
uniform vec4 coeffs; // cr_r, cr_g, cb_g, cb_b
void main() {
    // sampler2DRect uses unnormalized texel coordinates, texel centers
    // at x+0.5. Naive uv*size sampling reads exactly `size` at uv=1.0 —
    // the boundary between the last valid texel and the first PADDING
    // texel (vtdec row-aligns the backing surface), so LINEAR filtering
    // blends valid edge columns 50/50 with padding bytes — the bright
    // cyan vertical line artifact at the frame edge. Map uv onto texel
    // centers [0.5, size-0.5] instead: edges sample real content only.
    float y = texture(ytex, uv * (ysize - 1.0) + 0.5).r;
    vec2 cbcr = texture(uvtex, uv * (uvsize - 1.0) + 0.5).rg;
    y = (y - 0.0625) * 1.164;
    float cb = cbcr.r - 0.5;
    float cr = cbcr.g - 0.5;
    frag = vec4(
        y + coeffs.x * cr,
        y - coeffs.y * cr - coeffs.z * cb,
        y + coeffs.w * cb,
        1.0
    );
}
";
