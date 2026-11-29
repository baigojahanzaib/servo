/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Windows D3D11 frame extraction front-end.
//!
//! Frame flow (feather/docs/d3d11-video-interop-design.md):
//!
//! 1. caps negotiation requests `video/x-raw(memory:D3D11Memory)`, so
//!    gst's d3d11 plugin decodes into D3D11 textures end-to-end — the
//!    same hardware path production players use;
//! 2. each sample's buffer carries a `GstD3D11Memory` wrapping an
//!    `ID3D11Texture2D`;
//! 3. the texture's shared NT handle is extracted
//!    (`gst_d3d11_memory_get_nt_handle` in newer gst, or the DXGI
//!    shared-handle resource query) and imported into ANGLE via
//!    `EGL_ANGLE_d3d_texture_client_buffer`;
//! 4. keyed-mutex sync: the producer (decoder) and consumer (ANGLE
//!    import) synchronize through the texture's IDXGIKeyedMutex —
//!    acquire before bind, release after the compositor's frame ends.
//!
//! This module is a SKELETON: the types and control flow are real, but
//! the gst-d3d11 memory accessors are resolved at runtime and the
//! keyed-mutex dance is not implemented yet. Every extraction path
//! returns `None` until first-light probe evidence (servo PR #38)
//! confirms the d3d11 plugin is present and negotiating D3D11Memory on
//! real hardware — see the sequencing doc. Until then the renderer
//! falls through to the CPU path exactly as before.

use super::egl::EglImport;

/// What got extracted from one D3D11-backed gst buffer: everything
/// needed to import and later synchronize the frame.
pub struct D3d11Frame {
    /// Shared NT handle of the underlying ID3D11Texture2D.
    pub nt_handle: *mut std::ffi::c_void,
    /// Subresource index when the frame is one slice of a texture array.
    pub subresource_index: u32,
    pub width: u32,
    pub height: u32,
}

/// Probe whether the runtime gstreamer has a working d3d11 plugin.
/// Cheap enough for renderer construction: the absence of the decoder
/// element means D3D11Memory caps can never negotiate.
pub fn d3d11_plugin_present() -> bool {
    gstreamer::ElementFactory::find("d3d11h264dec").is_some()
}

/// Extract the D3D11 frame description from a sample whose buffer
/// carries GstD3D11Memory.
///
/// SKELETON: always returns `None`. Implementation requires resolving
/// the gst-d3d11 memory API — either linking gstreamer-d3d11-1.0 when
/// the shipped runtime exports it, or walking the GstMemory meta. The
/// right mechanism is a first-light decision informed by probe output
/// on the actual Windows rig, not something to guess at here.
pub unsafe fn extract_frame(
    _sample: &gstreamer::Sample,
    _egl: &EglImport,
) -> Option<D3d11Frame> {
    None
}

/// Caps string for the appsink template: prefer D3D11 memory so the
/// decode pipeline stays on GPU memory end-to-end; fall back is
/// handled by gstreamer's negotiation when no upstream element can
/// produce it.
pub fn sink_caps() -> gstreamer::Caps {
    gstreamer::Caps::builder("video/x-raw")
        .features(["memory:D3D11Memory"])
        .field("format", "NV12")
        .build()
}
