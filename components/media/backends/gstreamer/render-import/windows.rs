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

// ---------------------------------------------------------------------------
// Runtime-resolved gst-d3d11 memory API
//
// gstd3d11-1.0.dll ships inside the same gstreamer runtime the rest of
// the media backend already loads, but it is only present when the
// installation includes the d3d11 plugin — so all entry points are
// resolved at runtime with LoadLibrary/GetProcAddress. Absence (or an
// older runtime without the exports) degrades to the CPU path exactly
// like every other probe failure.
// ---------------------------------------------------------------------------

use std::ffi::c_void;
use std::sync::OnceLock;

type GstBool = i32; // gboolean
type IsD3d11Memory = unsafe extern "C" fn(*mut c_void) -> GstBool;
type GetResourceHandle = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type GetSubresourceIndex = unsafe extern "C" fn(*mut c_void) -> u32;
type GetNativeType = unsafe extern "C" fn(*mut c_void) -> u32;

struct D3d11Api {
    is_d3d11_memory: IsD3d11Memory,
    get_resource_handle: GetResourceHandle,
    get_subresource_index: GetSubresourceIndex,
    #[allow(dead_code)]
    get_native_type: GetNativeType,
}

unsafe extern "C" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const i8) -> *mut c_void;
}

fn d3d11_api() -> Option<&'static D3d11Api> {
    static API: OnceLock<Option<D3d11Api>> = OnceLock::new();
    API.get_or_init(|| unsafe {
        let wide: Vec<u16> = "gstd3d11-1.0.dll\0".encode_utf16().collect();
        let module = LoadLibraryW(wide.as_ptr());
        if module.is_null() {
            eprintln!("[video-import] probe: gstd3d11-1.0.dll not loadable — d3d11 extraction unavailable");
            return None;
        }
        unsafe fn resolve<T>(module: *mut c_void, name: &str) -> Option<T> {
            let cname = format!("{name}\0");
            let ptr = unsafe { GetProcAddress(module, cname.as_ptr() as *const i8) };
            if ptr.is_null() {
                return None;
            }
            Some(unsafe { std::mem::transmute_copy(&ptr) })
        }
        let api = D3d11Api {
            is_d3d11_memory: resolve(module, "gst_is_d3d11_memory")?,
            get_resource_handle: resolve(module, "gst_d3d11_memory_get_resource_handle")?,
            get_subresource_index: resolve(module, "gst_d3d11_memory_get_subresource_index")?,
            get_native_type: resolve(module, "gst_d3d11_memory_get_native_type")?,
        };
        eprintln!("[video-import] probe: gst-d3d11 memory API resolved");
        Some(api)
    })
    .as_ref()
}

/// Extract the D3D11 frame description from a sample whose buffer
/// carries GstD3D11Memory.
///
/// The resource handle IS the import token: ANGLE's
/// EGL_ANGLE_d3d_texture_client_buffer consumes the ID3D11Texture2D
/// pointer directly as the client buffer (the implementation performs
/// the shared-resource opening and keyed-mutex dance internally for
/// textures created with the keyed-mutex misc flag — the
/// Chromium/Firefox semantics). Per-plane NV12 textures arrive as one
/// memory block per plane in the buffer; the renderer imports each
/// plane it can find, keyed by subresource order.
pub unsafe fn extract_frame(
    sample: &gstreamer::Sample,
    _egl: &EglImport,
) -> Option<D3d11Frame> {
    let api = d3d11_api()?;
    let buffer = sample.buffer()?;

    // Frame dimensions come from the negotiated caps, not the memory
    // descriptors — cheaper and always present.
    let caps = sample.caps()?;
    let info = gstreamer_video::VideoInfo::from_caps(caps).ok()?;
    let width = info.width();
    let height = info.height();
    if width == 0 || height == 0 {
        return None;
    }

    for idx in 0..buffer.n_memory() {
        let memory = buffer.memory(idx)?;
        let memory_ptr = memory.as_ptr() as *mut c_void;
        if unsafe { (api.is_d3d11_memory)(memory_ptr) } == 0 {
            continue;
        }
        let resource = unsafe { (api.get_resource_handle)(memory_ptr) };
        if resource.is_null() {
            continue;
        }
        let subresource_index = unsafe { (api.get_subresource_index)(memory_ptr) };
        return Some(D3d11Frame {
            nt_handle: resource,
            subresource_index,
            width,
            height,
        });
    }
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
