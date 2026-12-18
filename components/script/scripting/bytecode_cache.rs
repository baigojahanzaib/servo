/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Spec Eff-1: SpiderMonkey `JS::Stencil` XDR bytecode disk cache helpers.
//!
//! Provides:
//! - Off-thread XDR stencil encoding (`JS::EncodeStencil`) and decoding (`JS::DecodeStencil`)
//! - Strict validator binding `(HTTP ETag / Last-Modified, raw-body SHA-256, charset, compile options, is_module)`
//! - Chrome `V8CodeCache`-style two-tier warm-run threshold (`< 1 KiB` never cached;
//!   `1 KiB..16 KiB` cached on 2nd load; `>= 16 KiB` cached on 1st load)
//! - Graceful corruption / build-ID mismatch fallback to source compilation.

use std::ffi::c_char;
use std::marker::PhantomData;
use std::mem::MaybeUninit;
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::Instant;

use http::HeaderMap;
use js::glue::CompileGlobalScriptToStencil_C;
use js::jsapi::JS::{
    DecodeStencil1, FrontendContext as RawFrontendContext, IsStencilCacheable,
    PrepareForInstantiate, ReadOnlyCompileOptions, ReadOnlyDecodeOptions, Stencil as RawStencil,
    StencilAddRef, StencilRelease, TranscodeRange, TranscodeResult,
};
use js::jsapi::already_AddRefed;
use js::jsapi::mozilla::RangedPtr;
use js::offthread::{CompilationResult, FrontendContext, InstantiationStorage, OffThreadToken};
use js::rust::{OwningCompileOptionsWrapper, Stencil, transform_str_to_source_text};
use net_traits::http_code_cache_validator_prefix;
use rustc_hash::FxHashSet;
use sha2::{Digest, Sha256};

use crate::scripting::script_execution::ScriptOptions;

// Off-thread MODULE compilation entry: the engine ships the
// FrontendContext-variant of `JS::CompileModuleScriptToStencil` as an
// exported public symbol (verified via nm on libjs_static — spike validated
// end-to-end producing a valid stencil). No `_C` glue shim exists for it in
// mozjs — unlike the global-script variant — but the ABI is identical to the
// cx-variant already bound directly in script_module.rs (already_AddRefed is
// register-returned on non-debug unix), so a direct extern declaration is
// correct here. Itanium mangling, utf8 variant.
// Windows: the MSVC return-ABI mismatch applies exactly as for the cx-variant
// (sec-win36) — the shim for it is follow-up work; windows callers must use
// the on-thread fallback until it lands.
#[cfg(not(target_os = "windows"))]
#[expect(unsafe_code)]
unsafe extern "C" {
    #[link_name = "_ZN2JS28CompileModuleScriptToStencilEPN2js15FrontendContextERKNS_22ReadOnlyCompileOptionsERNS_10SourceTextIN7mozilla8Utf8UnitEEE"]
    fn CompileModuleScriptToStencilFC(
        fc: *mut js::jsapi::JS::FrontendContext,
        options: *const ReadOnlyCompileOptions,
        src_buf: *mut js::jsapi::JS::SourceText<js::jsapi::mozilla::Utf8Unit>,
    ) -> already_AddRefed<RawStencil>;
}

// Windows MSVC variant: same oversized-return ABI trick as the sec-win36
// cx-variant shim — forces the memory-return classification MSVC uses for
// non-trivially-copyable C++ returns. The mangled name was generated with
// clang --target=x86_64-pc-windows-msvc and cross-validated: the same file
// reproduces the production-validated cx-variant mangling byte-for-byte, so
// the FC-variant string is trustworthy by construction.
#[cfg(target_os = "windows")]
#[repr(C)]
struct ModuleFcStencilAbiReturn {
    stencil: already_AddRefed<RawStencil>,
    _pad: [usize; 2],
}

#[cfg(target_os = "windows")]
#[expect(unsafe_code)]
unsafe extern "C" {
    #[link_name = "\u{1}?CompileModuleScriptToStencil@JS@@YA?AU?$already_AddRefed@UInitialStencilAndDelazifications@frontend@js@@@@PEAVFrontendContext@js@@AEBVReadOnlyCompileOptions@1@AEAV?$SourceText@TUtf8Unit@mozilla@@@1@@Z"]
    fn CompileModuleScriptToStencilFCAbi(
        fc: *mut js::jsapi::JS::FrontendContext,
        options: *const ReadOnlyCompileOptions,
        src_buf: *mut js::jsapi::JS::SourceText<js::jsapi::mozilla::Utf8Unit>,
    ) -> ModuleFcStencilAbiReturn;
}


/// Match `mozjs::offthread::STACK_SIZE`: ~2 MiB minus 2 pages to avoid THP allocation.
const STACK_SIZE: usize = 2048 * 1024 - 2 * 4096;

/// Scripts smaller than 1 KiB are never cached (decode overhead exceeds parse time).
pub(crate) const MIN_CODE_CACHE_BYTES: usize = 1024;

/// Scripts >= 16 KiB are cached on 1st load; scripts in 1 KiB..16 KiB are cached on 2nd load.
const EAGER_CODE_CACHE_BYTES: usize = 16 * 1024;

/// Bounded in-memory set of "seen" script URLs for the 1 KiB..16 KiB two-tier warm heuristic.
const MAX_SEEN_SCRIPT_URLS: usize = 4096;

/// Warm-tier seen-set with cross-restart persistence
/// (sec-audit-pageload-effectiveness): the two-tier heuristic was per-process,
/// so 1-16 KiB scripts — the dominant size class of framework chunks — never
/// reached disk no matter how often a site was visited across restarts. The
/// set is tiny (<= 4096 urls), so it is snapshotted to a JSON sidecar next to
/// the cache sqlite, loaded once per process and rewritten (on a helper
/// thread, off the script thread) at most every few seconds when dirty.
struct SeenSmallScripts {
    set: FxHashSet<String>,
    loaded: bool,
    dirty: bool,
    flush_pending: bool,
}

static SEEN_SMALL_SCRIPTS: LazyLock<Mutex<SeenSmallScripts>> =
    LazyLock::new(|| {
        Mutex::new(SeenSmallScripts {
            set: FxHashSet::default(),
            loaded: false,
            dirty: false,
            flush_pending: false,
        })
    });

fn seen_scripts_path() -> Option<std::path::PathBuf> {
    let sqlite_path = servo_config::pref!(network_http_disk_cache);
    if sqlite_path.is_empty() {
        return None;
    }
    std::path::Path::new(&sqlite_path)
        .parent()
        .map(|dir| dir.join("seen_small_scripts.json"))
}

fn load_seen_scripts(seen: &mut SeenSmallScripts) {
    seen.loaded = true;
    let Some(path) = seen_scripts_path() else {
        return;
    };
    let Ok(contents) = std::fs::read_to_string(&path) else {
        return;
    };
    if let Ok(urls) = serde_json::from_str::<Vec<String>>(&contents) {
        seen.set = urls.into_iter().collect();
    }
}

/// Trailing-edge debounce: one timer per dirty burst writes the full current
/// set two seconds after the first new sighting, so a page load's burst of
/// small-script sightings is captured in a single write. Sightings within
/// the final two seconds before a crash can be lost — bounded, versus the
/// total loss this replaces.
fn schedule_seen_flush(seen: &mut SeenSmallScripts) {
    if seen.flush_pending {
        return;
    }
    let Some(path) = seen_scripts_path() else {
        return;
    };
    seen.flush_pending = true;
    thread::spawn(move || {
        thread::sleep(std::time::Duration::from_secs(2));
        let urls: Vec<String> = {
            let mut seen = SEEN_SMALL_SCRIPTS.lock().unwrap();
            seen.flush_pending = false;
            if !seen.dirty {
                return;
            }
            seen.dirty = false;
            let mut urls: Vec<String> = seen.set.iter().cloned().collect();
            urls.sort_unstable();
            urls
        };
        // Union-merge with whatever is already on disk: in multiprocess
        // configurations each content process snapshots independently, and a
        // plain overwrite would drop siblings' sightings. Single-process
        // embedders are unaffected (the file is our own previous snapshot).
        let mut merged: FxHashSet<String> = urls.into_iter().collect();
        if let Ok(contents) = std::fs::read_to_string(&path) &&
            let Ok(existing) = serde_json::from_str::<Vec<String>>(&contents)
        {
            merged.extend(existing);
        }
        let mut urls: Vec<String> = merged.into_iter().collect();
        urls.sort_unstable();
        // The persisted snapshot must obey the same MAX_SEEN_SCRIPT_URLS
        // bound as the in-memory set: the runtime clear-on-full eviction
        // discards urls, and union-merging them back in here would both
        // resurrect evicted entries and grow the snapshot unboundedly —
        // a restored over-full set would then be wiped entirely by the
        // first unfamiliar script's clear-on-full.
        urls.truncate(MAX_SEEN_SCRIPT_URLS);
        let Ok(serialized) = serde_json::to_string(&urls) else {
            return;
        };
        let tmp_path = path.with_extension("json.tmp");
        if std::fs::write(&tmp_path, serialized).is_ok() {
            let _ = std::fs::rename(&tmp_path, &path);
        }
    });
}

static BYTECODE_PROF: LazyLock<bool> = LazyLock::new(|| {
    std::env::var("FEATHER_BYTECODE_PROF")
        .map(|v| v != "0" && !v.is_empty())
        .unwrap_or(false)
});

/// Chrome `V8CodeCache`-style two-tier heuristic:
/// - `< 1 KiB`: never cached.
/// - `>= 16 KiB`: cache on 1st load (large SPA bundles).
/// - `1 KiB..16 KiB`: mark seen on 1st load, cache on 2nd load.
pub(crate) fn should_cache_script(url: &str, raw_byte_len: usize) -> bool {
    if raw_byte_len < MIN_CODE_CACHE_BYTES {
        return false;
    }
    if raw_byte_len >= EAGER_CODE_CACHE_BYTES {
        return true;
    }
    let mut seen = SEEN_SMALL_SCRIPTS.lock().unwrap();
    if !seen.loaded {
        load_seen_scripts(&mut seen);
    }
    if seen.set.contains(url) {
        return true;
    }
    if seen.set.len() >= MAX_SEEN_SCRIPT_URLS {
        seen.set.clear();
    }
    seen.set.insert(url.to_owned());
    seen.dirty = true;
    schedule_seen_flush(&mut seen);
    false
}

/// Build the strict validator string binding HTTP entity headers (if present),
/// raw response bytes SHA-256, resolved character encoding, `ScriptOptions` bits,
/// and module flag.
pub(crate) fn build_code_cache_validator(
    headers: Option<&HeaderMap>,
    raw_bytes: &[u8],
    encoding_name: &str,
    script_options: ScriptOptions,
    is_module: bool,
) -> String {
    let prefix = headers
        .and_then(http_code_cache_validator_prefix)
        .unwrap_or_default();
    let digest = Sha256::digest(raw_bytes);
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    format!(
        "{prefix}sha256:{hex}|enc:{encoding_name}|opts:{}|mod:{}",
        script_options.bits(),
        u8::from(is_module),
    )
}

/// Returns true if response headers contain `Cache-Control: no-store`.
pub(crate) fn response_has_no_store(headers: Option<&HeaderMap>) -> bool {
    let Some(headers) = headers else {
        return false;
    };
    headers
        .get_all(http::header::CACHE_CONTROL)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .any(|v| v.to_ascii_lowercase().contains("no-store"))
}

/// Layout-compatible mirror of `mozilla::Vector<uint8_t, 0, mozilla::MallocAllocPolicy>`
/// (`JS::TranscodeBuffer`, see `mfbt/Vector.h`).
#[repr(C)]
struct MozillaTranscodeBuffer {
    begin: *mut u8,
    length: usize,
    capacity: usize,
    #[cfg(feature = "debugmozjs")]
    reserved: usize,
    #[cfg(feature = "debugmozjs")]
    entered: bool,
}

impl MozillaTranscodeBuffer {
    fn new() -> Self {
        Self {
            // Matches `CRAndStorage<0>::storage()` (`reinterpret_cast<uint8_t*>(sizeof(uint8_t))`).
            begin: 1usize as *mut u8,
            length: 0,
            capacity: 0,
            #[cfg(feature = "debugmozjs")]
            reserved: 0,
            #[cfg(feature = "debugmozjs")]
            entered: false,
        }
    }

    #[expect(unsafe_code)]
    fn as_slice(&self) -> &[u8] {
        if self.length == 0 || self.begin.is_null() || self.begin == (1usize as *mut u8) {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(self.begin, self.length) }
        }
    }
}

impl Drop for MozillaTranscodeBuffer {
    #[expect(unsafe_code)]
    fn drop(&mut self) {
        if self.capacity > 0 && !self.begin.is_null() && self.begin != (1usize as *mut u8) {
            unsafe { libc::free(self.begin as *mut libc::c_void) };
            self.begin = 1usize as *mut u8;
            self.length = 0;
            self.capacity = 0;
        }
    }
}

#[expect(unsafe_code)]
unsafe extern "C" {
    #[cfg(not(target_env = "msvc"))]
    #[link_name = "_ZN2JS13EncodeStencilEPN2js15FrontendContextEPNS0_8frontend32InitialStencilAndDelazificationsERN7mozilla6VectorIhLm0ENS6_17MallocAllocPolicyEEE"]
    fn js_encode_stencil_fc(
        fc: *mut RawFrontendContext,
        stencil: *mut RawStencil,
        buffer: *mut MozillaTranscodeBuffer,
    ) -> TranscodeResult;

    #[cfg(target_env = "msvc")]
    #[link_name = "?EncodeStencil@JS@@YA?AW4TranscodeResult@1@PEAVFrontendContext@js@@PEAUInitialStencilAndDelazifications@frontend@4@AEAV?$Vector@E$0A@VMallocAllocPolicy@mozilla@@@mozilla@@@Z"]
    fn js_encode_stencil_fc(
        fc: *mut RawFrontendContext,
        stencil: *mut RawStencil,
        buffer: *mut MozillaTranscodeBuffer,
    ) -> TranscodeResult;
}

/// Encode a SpiderMonkey `JS::Stencil` to XDR bytes using an existing `FrontendContext`.
/// Returns `None` if the stencil is not cacheable (e.g. asm.js) or encoding fails.
#[expect(unsafe_code)]
pub(crate) fn encode_stencil_with_fc(
    fc: &FrontendContext,
    raw_stencil: *mut RawStencil,
) -> Option<Vec<u8>> {
    if raw_stencil.is_null() {
        return None;
    }
    if !unsafe { IsStencilCacheable(raw_stencil) } {
        return None;
    }
    let mut buf = MozillaTranscodeBuffer::new();
    let res = unsafe { js_encode_stencil_fc(**fc, raw_stencil, &mut buf) };
    if res != TranscodeResult::Ok {
        return None;
    }
    let slice = buf.as_slice();
    if slice.is_empty() {
        return None;
    }
    Some(slice.to_vec())
}

/// Decode XDR bytes into a `JS::Stencil` using an existing `FrontendContext`.
/// Ensures 8-byte buffer alignment required by SpiderMonkey XDR (`JS::IsTranscodingBytecodeAligned`).
#[expect(unsafe_code)]
pub(crate) fn decode_stencil_with_fc(
    fc: &FrontendContext,
    xdr_bytes: &[u8],
    introduction_type: *const c_char,
) -> Result<Stencil, TranscodeResult> {
    if xdr_bytes.is_empty() {
        return Err(TranscodeResult::Failure_BadDecode);
    }

    // Ensure 8-byte alignment for SpiderMonkey's XDR decoder.
    let aligned_storage: Vec<u64>;
    let ptr: *const u8 = if (xdr_bytes.as_ptr() as usize) % 8 == 0 {
        xdr_bytes.as_ptr()
    } else {
        let words = xdr_bytes.len().div_ceil(8);
        aligned_storage = {
            let mut v = vec![0u64; words];
            unsafe {
                std::ptr::copy_nonoverlapping(
                    xdr_bytes.as_ptr(),
                    v.as_mut_ptr() as *mut u8,
                    xdr_bytes.len(),
                );
            }
            v
        };
        aligned_storage.as_ptr() as *const u8
    };

    let mut decode_opts: ReadOnlyDecodeOptions = unsafe { std::mem::zeroed() };
    decode_opts.borrowBuffer = false;
    decode_opts.usePinnedBytecode = false;
    decode_opts.introductionType = introduction_type;
    decode_opts.introductionLineno = 1;
    decode_opts.introductionOffset = 0;

    let range = TranscodeRange {
        _phantom_0: PhantomData,
        mStart: RangedPtr {
            _phantom_0: PhantomData,
            mPtr: ptr as *mut u8,
        },
        mEnd: RangedPtr {
            _phantom_0: PhantomData,
            mPtr: unsafe { ptr.add(xdr_bytes.len()) as *mut u8 },
        },
    };

    let mut raw_stencil: *mut RawStencil = std::ptr::null_mut();
    let res = unsafe { DecodeStencil1(**fc, &decode_opts, &range, &mut raw_stencil) };
    if res != TranscodeResult::Ok || raw_stencil.is_null() {
        return Err(if res == TranscodeResult::Ok {
            TranscodeResult::Failure_BadDecode
        } else {
            res
        });
    }
    Ok(unsafe {
        Stencil::from_raw(already_AddRefed {
            _phantom_0: PhantomData,
            mRawPtr: raw_stencil,
        })
    })
}

/// Refcounted sendable handle to a `JS::Stencil` for background XDR encoding.
struct SendableStencil(*mut RawStencil);

#[expect(unsafe_code)]
unsafe impl Send for SendableStencil {}

impl Drop for SendableStencil {
    #[expect(unsafe_code)]
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { StencilRelease(self.0) };
        }
    }
}

/// Spawn a background thread that encodes `stencil` into XDR bytes without blocking
/// main-thread instantiation, then delivers the bytes to `on_encoded`.
#[expect(unsafe_code)]
pub(crate) fn spawn_background_stencil_encode<E>(raw_stencil: *mut RawStencil, url_for_log: String, on_encoded: E)
where
    E: FnOnce(Vec<u8>) + Send + 'static,
{
    if raw_stencil.is_null() || !unsafe { IsStencilCacheable(raw_stencil) } {
        return;
    }
    unsafe { StencilAddRef(raw_stencil) };
    let handle = SendableStencil(raw_stencil);
    let _ = thread::Builder::new()
        .name("StencilXdrEncode".to_owned())
        .stack_size(STACK_SIZE)
        .spawn(move || {
            let t0 = Instant::now();
            let fc = FrontendContext::new(None);
            fc.set_stack_quota(STACK_SIZE);
            if let Some(bytes) = encode_stencil_with_fc(&fc, handle.0) {
                if *BYTECODE_PROF {
                    eprintln!(
                        "[bytecode-cache] ENCODE url={} xdr_bytes={} elapsed_ms={:.2}",
                        url_for_log,
                        bytes.len(),
                        t0.elapsed().as_secs_f64() * 1000.0
                    );
                }
                on_encoded(bytes);
            }
            drop(handle);
        });
}

/// Compile a classic script to a `JS::Stencil` off-thread, optionally encoding the
/// resulting stencil to XDR in the background for the disk bytecode cache.
#[expect(unsafe_code)]
pub(crate) fn compile_to_stencil_offthread_and_cache<F, E>(
    options: *const ReadOnlyCompileOptions,
    source: Arc<String>,
    url_for_log: String,
    on_encoded: Option<E>,
    callback: F,
) -> Option<thread::JoinHandle<Option<CompilationResult>>>
where
    F: FnOnce(CompilationResult) -> Option<CompilationResult> + Send + 'static,
    E: FnOnce(Vec<u8>) + Send + 'static,
{
    let fc = FrontendContext::new(None);
    let options = OwningCompileOptionsWrapper::new_for_fc(&fc, options);
    let handle = thread::Builder::new()
        .name("OffThread Compile".to_owned())
        .stack_size(STACK_SIZE)
        .spawn(move || {
            let t0 = Instant::now();
            fc.set_stack_quota(STACK_SIZE);

            let mut source_text = transform_str_to_source_text(&source);
            let mut uninit_stencil = MaybeUninit::uninit();
            unsafe {
                CompileGlobalScriptToStencil_C(
                    *fc,
                    options.read_only(),
                    &mut source_text,
                    uninit_stencil.as_mut_ptr(),
                );
            }
            let raw_stencil = unsafe { uninit_stencil.assume_init() };
            let stencil = unsafe { Stencil::from_raw(raw_stencil) };

            let mut storage = InstantiationStorage::default();
            let ok = !stencil.is_null() &&
                unsafe { PrepareForInstantiate(*fc, *stencil, storage.as_mut_ptr()) };

            if *BYTECODE_PROF {
                eprintln!(
                    "[bytecode-cache] MISS compile url={} src_bytes={} ok={} elapsed_ms={:.2}",
                    url_for_log,
                    source.len(),
                    ok,
                    t0.elapsed().as_secs_f64() * 1000.0
                );
            }

            if ok {
                if let Some(on_encoded) = on_encoded {
                    spawn_background_stencil_encode(*stencil, url_for_log, on_encoded);
                }
            }

            let stencil = if ok { Some(stencil) } else { None };
            callback(CompilationResult {
                stencil,
                storage,
                fc,
                compile_options: options,
            })
        })
        .ok();
    handle
}

/// Decode cached XDR stencil bytes off-thread, falling back transparently to compiling
/// `fallback_source` on the same worker thread if decoding fails (corrupt bytes or
/// build-ID mismatch).
#[expect(unsafe_code)]
#[expect(clippy::too_many_arguments)]
/// Off-thread MODULE compilation, mirroring [`compile_to_stencil_offthread_and_cache`]
/// for classic scripts. Compiles the source with the engine's
/// FrontendContext-variant module entry on a dedicated worker thread, prepares
/// instantiation storage there as well, and delivers a [`CompilationResult`]
/// through `callback` — the caller re-queues instantiation onto the script
/// thread exactly like the classic path. `on_encoded` fires with the XDR bytes
/// when caching applies. Unix-only until the windows ABI shim lands; callers
/// must cfg-gate with an on-thread fallback.
#[expect(unsafe_code)]
pub(crate) fn compile_module_to_stencil_offthread_and_cache<F, E>(
    options: *const ReadOnlyCompileOptions,
    source: Arc<String>,
    url_for_log: String,
    on_encoded: Option<E>,
    callback: F,
) -> Option<thread::JoinHandle<Option<CompilationResult>>>
where
    F: FnOnce(CompilationResult) -> Option<CompilationResult> + Send + 'static,
    E: FnOnce(Vec<u8>) + Send + 'static,
{
    let fc = FrontendContext::new(None);
    let options = OwningCompileOptionsWrapper::new_for_fc(&fc, options);
    let handle = thread::Builder::new()
        .name("OffThread Module Compile".to_owned())
        .stack_size(STACK_SIZE)
        .spawn(move || {
            let t0 = Instant::now();
            fc.set_stack_quota(STACK_SIZE);

            let mut source_text = transform_str_to_source_text(&source);
            #[cfg(not(target_os = "windows"))]
            let stencil = unsafe {
                Stencil::from_raw(CompileModuleScriptToStencilFC(
                    *fc,
                    options.read_only(),
                    &mut source_text,
                ))
            };
            #[cfg(target_os = "windows")]
            let stencil = unsafe {
                Stencil::from_raw(
                    CompileModuleScriptToStencilFCAbi(*fc, options.read_only(), &mut source_text)
                        .stencil,
                )
            };

            let mut storage = InstantiationStorage::default();
            let ok = !stencil.is_null() &&
                unsafe { PrepareForInstantiate(*fc, *stencil, storage.as_mut_ptr()) };

            if *BYTECODE_PROF {
                eprintln!(
                    "[bytecode-cache] MODULE MISS compile-offthread url={} src_bytes={} ok={} elapsed_ms={:.2}",
                    url_for_log,
                    source.len(),
                    ok,
                    t0.elapsed().as_secs_f64() * 1000.0
                );
            }

            if ok {
                if let Some(on_encoded) = on_encoded {
                    spawn_background_stencil_encode(*stencil, url_for_log, on_encoded);
                }
            }

            let stencil = if ok { Some(stencil) } else { None };
            callback(CompilationResult {
                stencil,
                storage,
                fc,
                compile_options: options,
            })
        })
        .ok();
    handle
}

#[expect(unsafe_code)]
pub(crate) fn decode_stencil_offthread<F, C, E>(
    options: *const ReadOnlyCompileOptions,
    xdr_bytes: Vec<u8>,
    fallback_source: Arc<String>,
    introduction_type: *const c_char,
    url_for_log: String,
    on_corrupt: C,
    on_fallback_encoded: Option<E>,
    callback: F,
) -> Option<thread::JoinHandle<Option<CompilationResult>>>
where
    F: FnOnce(CompilationResult) -> Option<CompilationResult> + Send + 'static,
    C: FnOnce() + Send + 'static,
    E: FnOnce(Vec<u8>) + Send + 'static,
{
    let fc = FrontendContext::new(None);
    let options = OwningCompileOptionsWrapper::new_for_fc(&fc, options);
    let intro_ptr_addr = introduction_type as usize;
    let handle = thread::Builder::new()
        .name("OffThread XDR Decode".to_owned())
        .stack_size(STACK_SIZE)
        .spawn(move || {
            let t0 = Instant::now();
            fc.set_stack_quota(STACK_SIZE);

            let decode_res =
                decode_stencil_with_fc(&fc, &xdr_bytes, intro_ptr_addr as *const c_char);
            match decode_res {
                Ok(stencil) => {
                    let mut storage = InstantiationStorage::default();
                    let ok = !stencil.is_null() &&
                        unsafe { PrepareForInstantiate(*fc, *stencil, storage.as_mut_ptr()) };
                    if ok {
                        if *BYTECODE_PROF {
                            eprintln!(
                                "[bytecode-cache] HIT decode url={} xdr_bytes={} src_bytes={} elapsed_ms={:.2}",
                                url_for_log,
                                xdr_bytes.len(),
                                fallback_source.len(),
                                t0.elapsed().as_secs_f64() * 1000.0
                            );
                        }
                        return callback(CompilationResult {
                            stencil: Some(stencil),
                            storage,
                            fc,
                            compile_options: options,
                        });
                    }
                    // PrepareForInstantiate failed on decoded stencil; delete and fall back.
                    on_corrupt();
                },
                Err(err) => {
                    if *BYTECODE_PROF {
                        eprintln!(
                            "[bytecode-cache] CORRUPT/FALLBACK url={} err={:?} elapsed_ms={:.2}",
                            url_for_log,
                            err,
                            t0.elapsed().as_secs_f64() * 1000.0
                        );
                    }
                    on_corrupt();
                },
            }

            // Transparent fallback: compile from source on a fresh FrontendContext so any
            // decode error state does not pollute frontend diagnostics.
            let fallback_fc = FrontendContext::new(None);
            fallback_fc.set_stack_quota(STACK_SIZE);
            let fallback_options =
                OwningCompileOptionsWrapper::new_for_fc(&fallback_fc, options.read_only());

            let mut source_text = transform_str_to_source_text(&fallback_source);
            let mut uninit_stencil = MaybeUninit::uninit();
            unsafe {
                CompileGlobalScriptToStencil_C(
                    *fallback_fc,
                    fallback_options.read_only(),
                    &mut source_text,
                    uninit_stencil.as_mut_ptr(),
                );
            }
            let raw_stencil = unsafe { uninit_stencil.assume_init() };
            let stencil = unsafe { Stencil::from_raw(raw_stencil) };

            let mut storage = InstantiationStorage::default();
            let ok = !stencil.is_null() &&
                unsafe { PrepareForInstantiate(*fallback_fc, *stencil, storage.as_mut_ptr()) };

            if ok {
                if let Some(on_encoded) = on_fallback_encoded {
                    spawn_background_stencil_encode(*stencil, url_for_log, on_encoded);
                }
            }

            let stencil = if ok { Some(stencil) } else { None };
            callback(CompilationResult {
                stencil,
                storage,
                fc: fallback_fc,
                compile_options: fallback_options,
            })
        })
        .ok();
    handle
}

/// Keep `OffThreadToken` imported cleanly for callers that expect it.
#[allow(dead_code)]
type _UnusedOffThreadToken = OffThreadToken;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_tier_warm_heuristic_respects_thresholds() {
        assert!(!should_cache_script("https://example.test/tiny.js", 512));
        assert!(should_cache_script("https://example.test/big.js", 20_000));

        // 1 KiB..16 KiB: first load marks seen (false), second load caches (true).
        let medium_url = "https://example.test/medium-unique-1.js";
        assert!(!should_cache_script(medium_url, 4096));
        assert!(should_cache_script(medium_url, 4096));
    }

    #[test]
    fn validator_binds_etag_body_encoding_and_options() {
        let mut h1 = HeaderMap::new();
        h1.insert(http::header::ETAG, "\"v1\"".parse().unwrap());
        let mut h2 = HeaderMap::new();
        h2.insert(http::header::ETAG, "\"v2\"".parse().unwrap());

        let v1 = build_code_cache_validator(Some(&h1), b"var a = 1;", "UTF-8", ScriptOptions::External, false);
        let v1_same = build_code_cache_validator(Some(&h1), b"var a = 1;", "UTF-8", ScriptOptions::External, false);
        let v_etag = build_code_cache_validator(Some(&h2), b"var a = 1;", "UTF-8", ScriptOptions::External, false);
        let v_body = build_code_cache_validator(Some(&h1), b"var a = 2;", "UTF-8", ScriptOptions::External, false);
        let v_enc = build_code_cache_validator(Some(&h1), b"var a = 1;", "windows-1252", ScriptOptions::External, false);
        let v_opts = build_code_cache_validator(
            Some(&h1),
            b"var a = 1;",
            "UTF-8",
            ScriptOptions::External | ScriptOptions::MutedErrors,
            false,
        );

        assert_eq!(v1, v1_same);
        assert!(v1.starts_with("etag:\"v1\"|"));
        assert_ne!(v1, v_etag);
        assert_ne!(v1, v_body);
        assert_ne!(v1, v_enc);
        assert_ne!(v1, v_opts);
    }
}
