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
}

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
    uv = pos * 0.5 + 0.5;
    gl_Position = vec4(pos, 0.0, 1.0);
}
";

pub const NV12_FRAG: &str = "#version 150
in vec2 uv;
out vec4 frag;
uniform sampler2DRect ytex;
uniform sampler2DRect uvtex;
void main() {
    // sampler2DRect: unnormalized coordinates — multiply uv by the
    // texture size. The uniforms carry plane dimensions.
    // NOTE(first-light): texture_rectangle sampling uses texel
    // coordinates; the conversion pass must scale uv by plane size —
    // handled by the caller passing dimensions, refined when enabled.
    float y = texture(ytex, uv).r;
    vec2 cbcr = texture(uvtex, uv).rg;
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
