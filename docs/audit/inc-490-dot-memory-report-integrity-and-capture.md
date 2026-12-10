# Increment 490 — Memory report integrity, capture route and historical controls

Status: source-backed continuation of inc-489-dot-heavy-tab-memory-attribution.md (draft #1125); native decomposition remains OPEN. No merges requested. Source snapshots: Servo 6cc16f4c646516ec06110f64bb3830f9d24e419b; Feather dd3eea7b445353d16f48a48f0640e595c9f13f6f. The authoring container has no cargo/rustc or cloneable GitHub network (DNS failed); cgroup memory.max=4294967296. All new Rust changes are uncompiled.

## Prior native evidence recovered (different workloads/builds)

Feather docs/audit/inc-35-cluely-memory-attribution.md records headless release Cluely after ~18s, 1052.0 MiB RSS:
- WebRender images 169.6 MiB
- layout box tree 116.2 MiB
- image cache 65.5 MiB
- HTTP memory cache 20.8 MiB
- JS malloc heap 16.9 MiB; JS GC used 10.2 MiB
- system heap allocated 366.5 MiB; jemalloc allocated 304.6 MiB (overlapping global counters, NOT additive to the above leaves).

The six selected logical leaf categories sum to 399.2 MiB, or 37.95% of the RSS magnitude; this is not an independently measured resident subset. Do not infer the remaining 652.8 MiB is a leak or a particular owner. Feather inc-36-cluely-media-strip-memory.md: removing video then forcing GC reduced RSS from 1052.0 to 946.3 MiB and system allocated from 366.5 to 326.6 MiB, with WR images and box tree unchanged. This rules out a dominant video explanation in that historical fixture, not in all sites. Servo inc-319-mse-memory-attribution.md shows a resolution-dependent software-GL video working set on another workload; don't transfer it to GitHub.

Feather inc-246-macos-memory-pressure-positive-result.md records a separate controlled fixture where footprint fell 381 -> 120 MB and allocated heap ~374.6 -> 104.6 MB while RSS only fell 479.6 -> 475.4 MB. Retention and physical residency are different ledgers. This reinforces the requirement to record private commit, actual residency, and post-GC allocation bytes independently.

These are the original audit claims, not newly reproduced captures. They cannot assign a single byte of the Windows 3706 MB GitHub or 405 MB blank measurement.

## Reporter completion and safety

components/profile/mem.rs dispatches all requests, but then waits 20 seconds for each receiver individually. Lost reporters disappear from MemoryReportResult; the caller cannot distinguish no measurement from measured zero. components/shared/profile/mem.rs unwraps both request and response sends. With a bounded collector, a late reply can panic on a dropped receiver.

Servo draft #1126 adds reporter_statuses (registration name, PID if received, leaf count, dispatch/reply outcome), shared 20s reply deadline, nonpanicking late reply. Harvest already queued replies after deadline without waiting further. Tests cover response with zero leaves vs missing, late send. Native tests unrun. The timeout is a shared receive deadline, not a hard deadline for synchronous dispatch or an internal subsystem traversal. The status field changes the result contract; same-build engine and shell must be used. Received means channel-level success only.

Servo #1122 follow-up commit 36aee4d8cf9f40ccca5dd0eef7cf9c75cb8c1da1 corrects an authoring oversight: the crate-level deny(unsafe_code) exception for system_reporter excluded Windows; new PSAPI calls require the exception on Windows. Still needs native compile.

## SpiderMonkey measurement failure and granularity

components/script/runtime/script_runtime.rs, get_reports:
- existing CollectServoSizes wrapper returns only six coarse counters: gcHeapUsed, gcHeapUnused, gcHeapAdmin, gcHeapDecommitted, mallocHeap, nonHeap.
- failure exits before clearing borrowed MALLOC_SIZE_OF_OPS pointer, ALREADY_COMPUTED_OBJECTS, and partial DOM_OBJECT_SIZES accumulated by callbacks.
- draft #1128 clears stale partial DOM state, always clears pointer and ignore set after the C++ call, discards partial results on failure, and logs. Missing mandatory JS aggregate leaves invalidate the JS measurement even if the reporter responds. No failure-injection test executed; lane should add/execute one.
- pinned mozjs 0.28.0 public binding docs show RuntimeStats, RealmStats.classInfo, scriptsGCHeap, scriptsGCBuffers and ZoneStats.stringInfo/shapeInfo/prop-map fields. RuntimeStats is a C++ object with a vtable, vectors and constructors, not a plain zeroable stats struct; do not manufacture it in Rust or fabricate new fields in ServoSizes. The C++ aggregate bridge must be version-locked, compiled against matching headers, use constructed stats and destruct them, use coarse-grained collection where possible, aggregate zone-shared and realm-specific classes once, and leave DOM private allocations out of JS subtotal. Reference: https://doc.servo.org/mozjs/jsapi/JS/struct.RuntimeStats.html ; https://doc.servo.org/mozjs/jsapi/JS/struct.RealmStats.html ; https://doc.servo.org/mozjs/jsapi/JS/struct.ZoneStats.html (0.28.0 as retrieved). No ABI changes or upstream filing made; exact dependency bridge and native validation remain open.
- Existing MallocSizeOf impl for Stylo Locked<T> returns 0 (components/malloc_size_of/lib.rs), which can omit nested payloads. vendor/stylo/style/shared_lock.rs guards data in UnsafeCell; do not use read_unchecked to inflate coverage. Need guarded fallible measurement with ownership and contention tracking. #1119 AtomicRefCell skips also remain a coverage gap, not zero allocations.

## Actual shell capture route

Feather shell-new/src/main.rs already handles FEATHER_MEMREP but only inside RedrawRequested, emits largest 80 sorted path strings and rounded MiB, loses PID/kind and missing reporter info. Quiet idle can starve reports. Older tests/memory-attribution/measure.py also omits the current results envelope in flatten_reports, discards PID/kind, and uses substring sums; cannot be used to reconcile current results. Exposing navigator.servo diagnostics globally to a live third-party site is unnecessary.

Feather draft #934 (main) is the companion raw-capture-only change: run interval check in about_to_wait, opt-in Servo wake heartbeat (no synthetic redraw request), one outstanding collection, FEATHER_MEMREP_RAW=1 emits [memreport-json] single-line JSON with request/completion Unix milliseconds, elapsed time, and the complete serialized result. Legacy rounded-text mode remains. Use a disposable isolated profile; raw paths can contain URLs, keep logs private. No change to normal launch when FEATHER_MEMREP unset. Rust compilation and native idle/loaded capture unrun.

### Native handoff

Use same-machine release shell-new + Servo checkout incorporating the individually validated instrumentation PRs (not automatically merge). Run PowerShell:
    $env:FEATHER_MEMREP = '20'
    $env:FEATHER_MEMREP_RAW = '1'
    # launch the validated release binary with its disposable profile; capture stderr to a new file.
    python tests/memory-attribution/sample_process_tree.py --pid PID --label blank-r1 --seconds 60 --interval 1 --output blank-r1.jsonl

Use corresponding GitHub scenario, repeat five times, compare diagnostics-off controls. Retain full raw JSON and external process samples; match request/completion windows with OS samples and record skew, report failures, timing and instrumentation overhead. For the native full decomposition still need SWGL/surface/driver accounting, detailed SpiderMonkey bridge, safe Stylo traversal, allocator/native memory maps and independent ownership reconciliation (inc-489). No numerical attribution ranking for Windows until captured. No reduction patches.
