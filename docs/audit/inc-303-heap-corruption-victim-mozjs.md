# Audit increment 303 — heap corruption victim identified: SpiderMonkey script memory; off-thread compile subsystem prime suspect

## Victim identification (first direct evidence of the dig)
Heap-region minidump instrumentation (write_heap_minidump in shell crashdump.rs, per-PID filenames) captured full process memory at 0xc0000374 death. Register-correlated victim-region analysis (victim.py/stringscan.py): the corrupted heap region is dense with JavaScript source text — react-dom bundles, github chunk js-parse artifacts, CSP strings. Victim = SpiderMonkey script-memory allocations in the windows system heap. Replication census across two further dumps: mozjs memory consistently a major heap tenant (24-32 large js-bearing regions per death).

## Suspect convergence
The off-thread script compile + XDR bytecode-cache subsystem (components/script/scripting/bytecode_cache.rs, fleet-original via #177/#185, never upstream-reviewed) fits every accumulated constraint:
- victim memory family exactly matches (script source/parse artifacts)
- concurrency requirement (multiple scripts compile in parallel workers per page)
- load dependence (compile volume scales with content weight)
- era variance (content-dependent bundle sizes/counts)
- system-heap C++ memory (mozjs allocations are system-malloc not jemalloc)
- media independence; construction-era timing

## Confirmed defects in the subsystem (pre-verdict, audit-level)
1. Filename CString UAF: CompileOptionsWrapper owns the filename CString rust-side; the worker's OwningCompileOptions is a shallow C++ copy holding the pointer; the rust owner drops on the main thread before/while the worker compiles. UAF read (not itself corrupting, but diagnostic of the lifetime discipline).
2. Zero-copy source text: transform_str_to_source_text borrows the rust String buffer (ownsUnits_=false); lifetime correct only within the worker closure — delazification-time source retention unverified.
3. Detached worker threads: JoinHandles dropped immediately at both call sites.
4. Background XDR-encode thread reads stencil concurrently with main-thread instantiation; stencil refcounting is atomic-addref but internal access synchronization unverified.

## Status at writing
Discriminating battery in flight: FEATHER_NO_BYTECODECACHE / FEATHER_NO_SCRIPTASYNC levers vs control, interleaved era-controlled. Verdict determines fix scope.
