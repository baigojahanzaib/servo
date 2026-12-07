# inc-327 — heap corruption: rust exonerated wholesale, corruption reproduces on empty pages

Status: dig-in-progress writeup. Supersedes the suspect ordering of inc-303/304.

## What this increment establishes

1. **Rust-side ownership exonerated (mimalloc isolation experiment).** All rust allocations
   moved out of the shared ucrt heap into a private mimalloc heap (servo-allocator crate patched,
   windows platform module). Corruption deaths continued with byte-identical signatures
   (0xc0000374 heap-corruption at the same ntdll heap-decode fault; replicated across 8+ WER
   crash dumps). Since rust memory no longer exists in the corrupted heap at all, the
   rust-side ownership/unsafe surface is exonerated as the corruptor. Caveat: rust code writing
   through wild pointers *into native memory* is not exonerated — but the primary victim class
   (rust allocations as corruption victims) is eliminated.

2. **Corruption reproduces on about:blank — replicated.** An empty page (no content, no scripts,
   no media, no network fetches) corrupts the heap in 4/8 isolated rounds with genuine 0xc0000374
   captures, and within 4 seconds of startup in 3/10 rounds. Every page-content-driven theory is dead.
   Corruption lives in core browser machinery: compositor/GL render path, background networking/TLS,
   constellation/IPC, or mozjs runtime-idle internals.

3. **Corruption is continuous in hot eras**, ~4 exception events per minute in a single untouched
   idle instance. Era variance (hot/cold windows of 30-60+min) remains unexplained and makes
   single-battery results unreliable; all verdicts here used interleaved era-controlled batteries
   with capture-verified deaths.

## Exoneration chain (each with lever-verified batteries)

| suspect | experiment | verdict |
|---|---|---|
| media pipeline | structural (video-free pages die) + construction/teardown levers | exonerated (inc-302) |
| sqlite/http-cache | cache-off battery + replication | exonerated |
| layout/font/DirectWrite threading | layout1 serialization battery | exonerated |
| fleet bytecode cache encode/decode | interleaved ctl/nobc + replication | exonerated |
| off-thread compile machinery | noasync battery, capture-confirmed deaths | exonerated |
| mozjs offthread Ion compilation | NO_OFFTHREADION lever, verified engagement | exonerated |
| JIT wholesale (baseline+ion) | NO_JIT battery ctl 5/8 vs nojit 4/8 capYES | exonerated |
| GC incremental timing structure | GC_ATOMIC battery, deaths continue | weakly exonerated |
| rust ownership/unsafe surface | mimalloc allocator isolation | exonerated |

## Surviving suspect zone

Native C++ memory management active in every configuration including about:blank startup:

1. **ANGLE/GL compositor objects** — densest native memory population; the shared GL context is
   driven by both servo's compositing and the shell's egui painting; the shared-context creation
   *fails with BadMatch and retries unshared on every startup on the dig machine* — an error path
   creating/destroying native context objects, exactly the class of code where ownership-confusion
   double-frees live. Rust-side exoneration does not cover native object lifetimes driven from rust.
2. **Background networking/TLS** — aws-lc is native; update checker + geo lookup fire at every
   startup regardless of page. (Lever test in flight at time of writing.)
3. **mozjs runtime-idle internals** — GC helper threads (parallel marking/sweeping) have no servo
   lever and remain untested.
4. **Windows graphics stack itself** — the dig machine renders through Microsoft Basic Render
   Driver (software D3D11), a configuration nobody else exercises; driver-level latent bugs are
   possible and would fit the subsystem-independence of the corruption.

## Constraint chain (unchanged, hardened)

- victim = ucrt heap chunk headers (LFH structure damage), fault decoding null+0x24 replicated
- not overflow, not simple UAF-write (full pageheap never faulted at write-time; pageheap masks the race entirely)
- ownership-confusion race (double-free / duplicate-allocation class) remains the best-fitting mechanism
- corruption is near-constant in hot eras (~4/min idle), requires concurrency, is timing-sensitive

## Methodology lessons (banked)

- Static stack-scan of crash dumps produces garbage chains (frames jump incoherently across
  unrelated subsystems); only exception records and frames immediately above rsp are reliable.
- IFEO heap-validation flags keyed on the exe filename kill any mimalloc-configured binary at
  startup: cross-allocator memory passing exists in the startup path and is instantly fatal under
  validation — a map of exactly where ownership is muddy, exploitable for future audit.
- Harness discipline: capture-file growth is the only reliable death signal; taskkill //IM before
  every round; bash $! pids are not windows pids.
