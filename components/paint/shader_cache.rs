/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! On-disk WebRender shader/program cache (sec-spec-comp-1).
//!
//! WebRender compiles its GLSL programs at runtime; on cold start that costs
//! 150-600ms before first paint and can jank mid-scroll when a new program
//! variant is first needed. This module persists compiled program binaries
//! (`glProgramBinary`) under `<config_dir>/shader_cache/<driver-fingerprint>/`
//! keyed by the program's source digest, so subsequent runs skip compilation
//! entirely. The fingerprint subdirectory (GL vendor+renderer+version plus
//! the servo build) automatically invalidates the cache on driver or engine
//! upgrades, and any binary the driver rejects is deleted and falls back to
//! a source compile.

use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use webrender::{ProgramBinary, ProgramCache, ProgramCacheObserver};

static CACHE_HITS: AtomicUsize = AtomicUsize::new(0);
static CACHE_MISSES: AtomicUsize = AtomicUsize::new(0);
static CACHE_SAVED: AtomicUsize = AtomicUsize::new(0);

fn debug_enabled() -> bool {
    std::env::var("FEATHER_SHADER_CACHE_DBG").is_ok()
}

struct DiskProgramCache {
    cache_dir: PathBuf,
}

impl DiskProgramCache {
    fn path_for(&self, digest_hex: &str) -> PathBuf {
        self.cache_dir.join(format!("{digest_hex}.bin"))
    }

    fn evict_lru_if_needed(&self) {
        // 64 MiB cap across the fingerprint directory: delete oldest first.
        const CAP_BYTES: u64 = 64 * 1024 * 1024;
        let mut entries: Vec<(std::time::SystemTime, u64, PathBuf)> = Vec::new();
        let mut total = 0u64;
        if let Ok(read_dir) = std::fs::read_dir(&self.cache_dir) {
            for entry in read_dir.flatten() {
                if let Ok(meta) = entry.metadata() {
                    let modified = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                    total += meta.len();
                    entries.push((modified, meta.len(), entry.path()));
                }
            }
        }
        if total <= CAP_BYTES {
            return;
        }
        entries.sort_by_key(|(modified, _, _)| *modified);
        for (_, len, path) in entries {
            if total <= CAP_BYTES {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(len);
            }
        }
    }
}

impl ProgramCacheObserver for DiskProgramCache {
    fn save_shaders_to_disk(&self, entries: Vec<std::sync::Arc<ProgramBinary>>) {
        if debug_enabled() {
            eprintln!("[shader-cache] save_shaders_to_disk n={} dir={:?}", entries.len(), self.cache_dir);
        }
        std::fs::create_dir_all(&self.cache_dir).ok();
        for binary in entries {
            let digest_hex = binary.source_digest().to_string();
            let final_path = self.path_for(&digest_hex);
            if final_path.exists() {
                continue;
            }
            let Ok(bytes) = bincode::serialize(&*binary) else {
                continue;
            };
            // Atomic write: tmp + rename so a crash mid-write never leaves a
            // truncated cache entry.
            let tmp_path = self.cache_dir.join(format!("{digest_hex}.tmp"));
            if std::fs::write(&tmp_path, &bytes).is_ok() {
                std::fs::rename(&tmp_path, &final_path).ok();
                CACHE_SAVED.fetch_add(1, Ordering::Relaxed);
            }
        }
        self.evict_lru_if_needed();
        if debug_enabled() {
            eprintln!(
                "[shader-cache] saved={} hits={} misses={}",
                CACHE_SAVED.load(Ordering::Relaxed),
                CACHE_HITS.load(Ordering::Relaxed),
                CACHE_MISSES.load(Ordering::Relaxed)
            );
        }
    }

    fn set_startup_shaders(&self, _entries: Vec<std::sync::Arc<ProgramBinary>>) {
        // Startup prioritization is a no-op: digests are loaded lazily at
        // first use, which is exactly once per program per process.
    }

    fn try_load_shader_from_disk(
        &self,
        digest: &webrender::ProgramSourceDigest,
        program_cache: &Rc<ProgramCache>,
    ) {
        let digest_hex = digest.to_string();
        let path = self.path_for(&digest_hex);
        let Ok(bytes) = std::fs::read(&path) else {
            CACHE_MISSES.fetch_add(1, Ordering::Relaxed);
            if debug_enabled() {
                eprintln!("[shader-cache] miss {digest_hex}");
            }
            return;
        };
        match bincode::deserialize::<ProgramBinary>(&bytes) {
            Ok(binary) => {
                CACHE_HITS.fetch_add(1, Ordering::Relaxed);
                if debug_enabled() {
                    eprintln!("[shader-cache] hit {digest_hex}");
                }
                program_cache.load_program_binary(std::sync::Arc::new(binary));
            },
            Err(_) => {
                // Corrupt entry: delete and fall back to a source compile.
                std::fs::remove_file(&path).ok();
                CACHE_MISSES.fetch_add(1, Ordering::Relaxed);
            },
        }
    }

    fn notify_program_binary_failed(&self, program_binary: &std::sync::Arc<ProgramBinary>) {
        // The driver rejected this binary: drop it from disk so future runs
        // compile from source instead of failing repeatedly.
        let digest_hex = program_binary.source_digest().to_string();
        std::fs::remove_file(self.path_for(&digest_hex)).ok();
    }
}

/// Build a `ProgramCache` backed by disk persistence, or `None` when no
/// config directory is available (the cache silently disables rather than
/// ever affecting rendering correctness).
pub(crate) fn load_or_create(vendor: &str, renderer: &str, version: &str) -> Option<Rc<ProgramCache>> {
    let config_dir = servo_config::opts::get().cache_directory.clone();
    if debug_enabled() {
        eprintln!("[shader-cache] load_or_create cache_directory={config_dir:?}");
    }
    let config_dir = config_dir?;
    // Driver fingerprint: any driver upgrade or GPU change transparently
    // invalidates the cache by construction.
    let mut hasher = DefaultHasher::new();
    hasher.write(vendor.as_bytes());
    hasher.write(renderer.as_bytes());
    hasher.write(version.as_bytes());
    hasher.write(env!("CARGO_PKG_VERSION").as_bytes());
    let fingerprint = format!("{:016x}", hasher.finish());
    let cache_dir = config_dir.join("shader_cache").join(fingerprint);
    Some(ProgramCache::new(Some(Box::new(DiskProgramCache { cache_dir }))))
}
