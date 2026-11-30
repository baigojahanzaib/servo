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

// UPSTREAM EVIDENCE (gstd3d11memory.h, gstreamer main, verified
// line-level): `gst_d3d11_memory_get_nt_handle(GstD3D11Memory*,
// HANDLE*)` exists as public exported API (GST_D3D11_API), alongside
// `gst_d3d11_memory_get_resource_handle` for the raw ID3D11Resource.
// The functions live in the gstd3d11 shared library shipped with the
// Windows gst distribution, so they are resolved at runtime —
// LoadLibrary + GetProcAddress — rather than linked, matching how the
// EGL side resolves its own entry points.
//
// Because caps negotiation pins memory:D3D11Memory (sink_caps below),
// every buffer arriving at the appsink IS d3d11 memory by contract —
// no per-buffer type verification needed; a nonconforming buffer is a
// pipeline bug, and the accessor simply fails, which the None path
// handles.

type GstD3d11MemoryGetNtHandle = unsafe extern "C" fn(
    mem: *mut std::ffi::c_void,
    handle: *mut *mut std::ffi::c_void,
) -> i32;

// Accessor shape for `gst_d3d11_memory_get_resource_handle` — returns
// the ID3D11Resource (ID3D11Texture2D for video frames) directly.
// Exported since gstreamer 1.22 — unlike get_nt_handle, which is a
// 1.24+ addition absent from the shipped 1.22.x runtime.
type GstD3d11MemoryGetResourceHandle =
    unsafe extern "C" fn(mem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;

// `gst_d3d11_memory_get_subresource_index` -- which slice of the
// decoder's texture array this memory block owns. Exported since 1.22.
type GstD3d11MemoryGetSubresourceIndex =
    unsafe extern "C" fn(mem: *mut std::ffi::c_void) -> u32;

// `gst_d3d11_device_new_wrapped` -- packages a foreign ID3D11Device
// (ANGLE's) as a GstD3D11Device so gst's decoders can be steered onto
// it via the gst.d3d11.device.handle context (same-device injection).
type GstD3d11DeviceNewWrapped =
    unsafe extern "C" fn(device: *mut std::ffi::c_void) -> *mut std::ffi::c_void;

/// Runtime-resolved d3d11 memory accessors. Resolution failure (old
//  gst build without the export) means zero-copy is unavailable and
/// the renderer stays inert — correct graceful degradation.
pub struct D3d11Api {
    get_nt_handle: Option<GstD3d11MemoryGetNtHandle>,
    get_resource_handle: Option<GstD3d11MemoryGetResourceHandle>,
    is_d3d11_memory: Option<unsafe extern "C" fn(mem: *mut std::ffi::c_void) -> i32>,
    get_subresource_index: Option<GstD3d11MemoryGetSubresourceIndex>,
    device_new_wrapped: Option<GstD3d11DeviceNewWrapped>,
}

impl D3d11Api {
    /// Wrap a foreign device (ANGLE's) as a GstD3D11Device for context
    /// injection. The returned object is owned by the caller as a
    /// gstreamer mini-object; the player passes it into the NeedContext
    /// response without interpreting it.
    pub unsafe fn wrap_device(&self, device: *mut std::ffi::c_void) -> *mut std::ffi::c_void {
        match self.device_new_wrapped {
            Some(f) => unsafe { f(device) },
            None => std::ptr::null_mut(),
        }
    }
}

impl D3d11Api {
    /// Resolve the accessors from the already-loaded gstd3d11
    /// library. Returns None when the library or export is missing.
    ///
    /// NOTE(first-light): the exact module name must be validated on
    /// the rig — "gstd3d11-1.0.dll" is the cerbero convention, but the
    /// shipped bundle may rename it. GetModuleHandle (not LoadLibrary)
    /// is correct: the decoder plugin already pulled the library into
    /// the process, and probing must not alter load state.
    #[cfg(target_os = "windows")]
    pub unsafe fn resolve() -> Option<D3d11Api> {
        use std::ffi::CString;

        unsafe extern "system" {
            fn GetModuleHandleA(name: *const i8) -> *mut std::ffi::c_void;
            fn LoadLibraryA(name: *const i8) -> *mut std::ffi::c_void;
            fn GetProcAddress(
                module: *mut std::ffi::c_void,
                name: *const i8,
            ) -> *mut std::ffi::c_void;
        }

        // Rig-validated module name: the shipped msvc/cerbero runtime
        // names the shared library gstd3d11-1.0-0.dll (verified in the
        // alpha payload and the upstream 1.22.8 distribution) — the
        // unsuffixed name exists nowhere. Try both, suffixed first.
        let mut module: *mut std::ffi::c_void = std::ptr::null_mut();
        for name in ["gstd3d11-1.0-0.dll", "gstd3d11-1.0.dll"] {
            module = unsafe {
                GetModuleHandleA(CString::new(name).unwrap().as_ptr())
            };
            if !module.is_null() {
                break;
            }
        }
        // Load-order hardening: renderer construction races plugin use —
        // on a machine where the d3d11 decoder registers but no pipeline
        // has pulled the library in yet, GetModuleHandle alone would
        // fail resolution and zero-copy would never engage. LoadLibrary
        // on an already-loaded library is a refcount no-op, and loading
        // it ourselves is sound: the dll ships in the payload beside the
        // exe (flat layout — plain-name lookup finds it), it is a pure
        // shared library with no plugin registration side effects, and
        // the process would have loaded it the moment any d3d11 element
        // instantiated anyway.
        let module = if module.is_null() {
            unsafe { LoadLibraryA(CString::new("gstd3d11-1.0-0.dll").unwrap().as_ptr()) }
        } else {
            module
        };
        if module.is_null() {
            return None;
        }
        // gst_d3d11_memory_get_nt_handle is 1.24+ API — absent from the
        // shipped 1.22.x runtime. gst_d3d11_memory_get_resource_handle
        // exists since 1.22 and yields the same import token: ANGLE's
        // EGL_ANGLE_d3d_texture_client_buffer consumes the
        // ID3D11Texture2D pointer directly as the client buffer (the
        // implementation performs the shared-open internally), so the
        // resource handle IS the correct input on every runtime that
        // can run this code at all.
        let nt_sym = unsafe {
            GetProcAddress(
                module,
                CString::new("gst_d3d11_memory_get_nt_handle").unwrap().as_ptr(),
            )
        };
        let resource_sym = unsafe {
            GetProcAddress(
                module,
                CString::new("gst_d3d11_memory_get_resource_handle").unwrap().as_ptr(),
            )
        };
        if nt_sym.is_null() && resource_sym.is_null() {
            return None;
        }
        if nt_sym.is_null() {
            eprintln!(
                "[video-import] probe: get_nt_handle absent (pre-1.24 runtime) —                  using resource-handle accessor"
            );
        }
        let is_sym = unsafe {
            GetProcAddress(
                module,
                CString::new("gst_is_d3d11_memory").unwrap().as_ptr(),
            )
        };
        let subresource_sym = unsafe {
            GetProcAddress(
                module,
                CString::new("gst_d3d11_memory_get_subresource_index").unwrap().as_ptr(),
            )
        };
        let wrap_sym = unsafe {
            GetProcAddress(
                module,
                CString::new("gst_d3d11_device_new_wrapped").unwrap().as_ptr(),
            )
        };
        Some(D3d11Api {
            is_d3d11_memory: if is_sym.is_null() {
                None
            } else {
                Some(unsafe { std::mem::transmute(is_sym) })
            },
            get_nt_handle: if nt_sym.is_null() {
                None
            } else {
                Some(unsafe { std::mem::transmute(nt_sym) })
            },
            get_resource_handle: if resource_sym.is_null() {
                None
            } else {
                Some(unsafe { std::mem::transmute(resource_sym) })
            },
            get_subresource_index: if subresource_sym.is_null() {
                None
            } else {
                Some(unsafe { std::mem::transmute(subresource_sym) })
            },
            device_new_wrapped: if wrap_sym.is_null() {
                None
            } else {
                Some(unsafe { std::mem::transmute(wrap_sym) })
            },
        })
    }
}

/// Extract the D3D11 frame description from a sample whose buffer
/// carries GstD3D11Memory.
///
/// Requires the caller to have resolved the api once (renderer
/// construction) — resolution is process-global work, not per-frame.
/// Returns None when the buffer has no memory (CPU-path frames,
/// wrong negotiation) or the handle query fails.
#[cfg(target_os = "windows")]
pub unsafe fn extract_frame_with_api(
    sample: &gstreamer::Sample,
    api: &D3d11Api,
) -> Option<D3d11Frame> {
    let buffer = sample.buffer()?;
    // The first memory block is the video memory — d3d11 frames carry
    // exactly one per buffer in the decode path.
    let memory = unsafe {
        gstreamer_sys::gst_buffer_peek_memory(buffer.as_ptr() as *mut _, 0)
    };
    if memory.is_null() {
        return None;
    }

    // Union caps mean system-memory frames legitimately arrive here
    // (software-decoded content: odd profiles, codecs whose d3d11
    // decoder did not register on this hardware). Feeding non-d3d11
    // memory to the accessor would misread layout — verify per frame;
    // the CPU path takes the frame instead.
    if let Some(is_d3d11) = api.is_d3d11_memory {
        if unsafe { is_d3d11(memory as *mut _) } == 0 {
            static SYSMEM_LOGGED: std::sync::atomic::AtomicUsize =
                std::sync::atomic::AtomicUsize::new(0);
            let n = SYSMEM_LOGGED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n == 0 {
                eprintln!("[video-import] PATH: system-memory frame (software decode) — CPU path for these frames (further occurrences suppressed)");
            }
            return None;
        }
    }

    let handle = if let Some(get_resource_handle) = api.get_resource_handle {
        // Preferred path: the texture pointer IS the import token.
        unsafe { get_resource_handle(memory as *mut _) }
    } else if let Some(get_nt_handle) = api.get_nt_handle {
        let mut handle: *mut std::ffi::c_void = std::ptr::null_mut();
        let ok = unsafe { get_nt_handle(memory as *mut _, &mut handle) };
        if ok == 0 {
            return None;
        }
        handle
    } else {
        return None;
    };
    if handle.is_null() {
        static ACCESSOR_LOGGED: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        if !ACCESSOR_LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            eprintln!("[video-import] PATH: d3d11 memory but handle accessor FAILED — CPU path (further occurrences suppressed)");
        }
        return None;
    }

    static D3D11_LOGGED: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    if !D3D11_LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        eprintln!("[video-import] PATH: D3D11 frame extracted — zero-copy import ENGAGED");
    }

    let caps = sample.caps()?;
    let info = gstreamer_video::VideoInfo::from_caps(caps).ok()?;

    // Texture-array subresource: gst's d3d11 decoders allocate frames
    // as slices of shared texture arrays, so zero here would import
    // the WRONG slice for most frames. The accessor is 1.22 API and
    // resolution failure means the import cannot be correct -- decline
    // the frame to the CPU path rather than present garbage.
    let subresource_index = match api.get_subresource_index {
        Some(f) => unsafe { f(memory as *mut _) },
        None => {
            static SUBRES_LOGGED: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            if !SUBRES_LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                eprintln!("[video-import] PATH: subresource accessor absent -- CPU path (zero-copy needs correct array slices)");
            }
            return None;
        },
    };

    Some(D3d11Frame {
        nt_handle: handle,
        subresource_index,
        width: info.width(),
        height: info.height(),
    })
}

/// Legacy skeleton entry point retained for the build_frame dispatch
/// shape — always None until the renderer wires api resolution into
/// construction (a first-light enabling step, like everything else in
/// this crate).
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
    // Union, preference-ordered: D3D11 memory first so hardware decode
    // stays on GPU end-to-end; plain system memory second so software
    // decode paths (codecs whose d3d11 decoder failed to register on
    // this hardware, 10-bit profile fallbacks, odd streams) negotiate
    // cleanly instead of failing or round-tripping through
    // download+upload conversion. Per-frame verification in
    // extract_frame_with_api sorts them: d3d11 frames import,
    // system-memory frames take the CPU path. The bundled gst 1.22.8
    // msvc build compiles in h264/h265/vp8/vp9/av1/mpeg2 d3d11
    // decoders (verified in the plugin binary), but registration is
    // hardware-conditional per codec — inventory alone does not
    // guarantee negotiation.
    let mut caps = gstreamer::Caps::builder("video/x-raw")
        .features(["memory:D3D11Memory"])
        .field("format", "NV12")
        .build();
    caps.get_mut()
        .expect("freshly built caps are unique")
        .append(
            gstreamer::Caps::builder("video/x-raw")
                .field("format", "NV12")
                .build(),
        );
    caps
}

#[cfg(test)]
mod tests {
    #[test]
    fn union_caps_negotiate_system_memory_nv12() {
        gstreamer::init().unwrap();
        let caps = super::sink_caps();
        let serialized = caps.to_string();
        // The union must carry both structures, d3d11 first.
        assert!(
            serialized.contains("memory:D3D11Memory"),
            "d3d11 structure missing: {serialized}"
        );
        // System-memory NV12 caps (what a software decoder produces)
        // must intersect — i.e. negotiation succeeds.
        let sysmem: gstreamer::Caps = "video/x-raw, format=(string)NV12, width=(int)640, height=(int)480"
            .parse()
            .unwrap();
        assert!(
            caps.can_intersect(&sysmem),
            "software-decode NV12 cannot negotiate through union caps: {serialized}"
        );
        // And d3d11-memory caps must intersect too (hardware path intact).
        let d3d: gstreamer::Caps = "video/x-raw(memory:D3D11Memory), format=(string)NV12, width=(int)640, height=(int)480"
            .parse()
            .unwrap();
        assert!(
            caps.can_intersect(&d3d),
            "d3d11 NV12 cannot negotiate through union caps: {serialized}"
        );
        eprintln!("union caps serialized: {serialized}");
    }
}

/// Same-device injection (P0-3): package ANGLE's ID3D11Device as a
/// GstContext answering "gst.d3d11.device.handle". Returns the context
/// as a raw GstContext pointer (full ownership transferred to caller —
/// the player hands it to gst_element_set_context which consumes a
/// reference).
///
/// FFI contract, verified against gst-plugins-bad d3d11 sources: the
/// context structure carries a single field "device" of boxed type
/// GST_TYPE_D3D11_DEVICE. The type id is runtime-resolved because the
/// type is registered inside the gstd3d11 shared library. The wrapped
/// device object reference is consumed into the GValue (take_boxed),
/// whose copy/free hooks the type system registered — sound lifetime.
#[cfg(target_os = "windows")]
pub unsafe fn build_device_context(
    api: &D3d11Api,
    angle_device: *mut std::ffi::c_void,
) -> Option<*mut std::ffi::c_void> {
    use std::ffi::CString;

    if angle_device.is_null() {
        return None;
    }
    let wrapped = unsafe { api.wrap_device(angle_device) };
    if wrapped.is_null() {
        eprintln!("[video-import] injection: gst_d3d11_device_new_wrapped failed");
        return None;
    }

    // gst_d3d11_device_get_type — boxed type registration accessor,
    // exported since 1.22 alongside the rest of the d3d11 API.
    unsafe extern "system" {
        fn GetModuleHandleA(name: *const i8) -> *mut std::ffi::c_void;
        fn GetProcAddress(
            module: *mut std::ffi::c_void,
            name: *const i8,
        ) -> *mut std::ffi::c_void;
    }
    type GetType = unsafe extern "C" fn() -> usize;
    let module = unsafe { GetModuleHandleA(CString::new("gstd3d11-1.0-0.dll").unwrap().as_ptr()) };
    if module.is_null() {
        return None;
    }
    let sym = unsafe {
        GetProcAddress(
            module,
            CString::new("gst_d3d11_device_get_type").unwrap().as_ptr(),
        )
    };
    if sym.is_null() {
        eprintln!("[video-import] injection: device_get_type absent");
        return None;
    }
    let get_type: GetType = unsafe { std::mem::transmute(sym) };
    let gtype = unsafe { get_type() };

    unsafe extern "C" {
        fn gst_context_new(ctx_type: *const i8, persistent: i32) -> *mut std::ffi::c_void;
        fn gst_context_writable_structure(ctx: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
    }
    // glib boxed machinery, resolved through the already-linked glib
    // (gstreamer-sys links it, so plain extern linkage is sound).
    #[repr(C)]
    struct GValue {
        g_type: usize,
        data: [u64; 2],
    }
    unsafe extern "C" {
        fn g_value_init(value: *mut GValue, g_type: usize) -> *mut GValue;
        fn g_value_take_boxed(value: *mut GValue, boxed: *const std::ffi::c_void);
        fn g_value_unset(value: *mut GValue);
        fn gst_structure_set_value(
            structure: *mut std::ffi::c_void,
            fieldname: *const i8,
            value: *const GValue,
        );
    }

    let ctx = unsafe {
        gst_context_new(
            CString::new("gst.d3d11.device.handle").unwrap().as_ptr(),
            1, // persistent — survives state changes, correct for a device
        )
    };
    if ctx.is_null() {
        return None;
    }
    let structure = unsafe { gst_context_writable_structure(ctx) };
    if structure.is_null() {
        return None;
    }
    let mut value: GValue = unsafe { std::mem::zeroed() };
    unsafe {
        g_value_init(&mut value, gtype);
        g_value_take_boxed(&mut value, wrapped as *const _);
        gst_structure_set_value(structure, CString::new("device").unwrap().as_ptr(), &value);
        g_value_unset(&mut value);
    }
    eprintln!("[video-import] injection: same-device context built — decoder will allocate on ANGLE's device");
    Some(ctx)
}
