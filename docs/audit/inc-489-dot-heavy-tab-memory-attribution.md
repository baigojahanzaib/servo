# Increment 489 — Heavy-tab memory attribution: source audit and native capture gate

Status: PARTIAL / NATIVE MEASUREMENT BLOCKED. This is an ownership and instrumentation audit, not a measured subsystem breakdown or a memory-saving patch. No upstream filing or merge requested.

Source snapshot inspected: feather-engine 5a8775a020b7e15c643f28f880a2f0325516aeea (after #1121); target advanced to 6cc16f4c646516ec06110f64bb3830f9d24e419b during review. The latter's intervening anchor-positioning changes are unrelated to the instrumentation patches. Original Windows benchmark: https://github.com/baigojahanzaib/feather/blob/main/docs/audit/ram-benchmark-sp-vs-mp-windows.md (Feather f9b93d6 + Servo val-1076, NOT a new run of the inspected snapshot).

## Evidence ledger

| Scenario | Single-process median RSS (reported MB) | Multiprocess median RSS (reported MB) |
|---|---:|---:|
| Blank tab | 405 | 527 |
| One GitHub tab | 3706 | 4297 |
| Five heavy tabs | 7697 | 9239 |

Single GitHub peak: 3930 MB. Heavy-minus-blank median difference: 3301 MB (not a same-process paired delta). Single-process topology really was one OS process. Private commit tracked RSS within about 5% according to original report. The previous benchmark is a single run per scenario; clean samples exist but some original attempts crashed. It does not establish a subsystem ranking. No matched internal-report snapshots, allocation stacks or graphics residency captures were available.

The current authoring environment has no native checkout, no Rust toolchain, no working GitHub DNS for git clone, and a 4 GiB memory limit. Repository access is through authenticated GitHub file/branch APIs. No release build, native benchmark or Rust test has run here. Both reported totals remain fully unassigned to independently measured subsystem buckets. Do not present guessed shares as measurements.

## Ownership and coverage map

Paths refer to the inspected snapshot. Rows below are candidate owners, not additive totals.

| Owner | Existing source and coverage | Attribution required before reconciliation |
|---|---|---|
| SpiderMonkey | components/script/runtime/script_runtime.rs, get_reports / CollectServoSizes: GC used, unused, admin, decommitted, malloc and non-heap | Split objects, strings, scripts, shapes using the pinned mozjs 0.28.0 API or a carefully versioned stats bridge; count runtime/zone shared allocations once; exclude decommitted capacity from resident sums |
| DOM | components/script/dom/document/document.rs collect_reports; script runtime DOM callback reports detached objects and zombie globals separately; script thread unifies already-counted objects | Split element/text/attribute/other nodes; node and detached counts; distinguish layout/style embedded in node ownership; worker coverage and cross-thread shared objects |
| Layout | components/layout/layout_impl.rs collect_reports: box tree, fragments, stacking contexts, stylist, font context and image cache | Layout display-list leaf is literal zero, not measured zero; audit omitted fields and style sharing; count display lists at owning stage rather than duplicated references |
| Stylo | stylist and DOM layout data; components/script/dom/node/node.rs layout_data | Separate computed styles, rules, selector/style caches, per-node data from DOM and layout aggregates |
| WebRender backend | components/paint/paint.rs, painter.rs | Original output only fonts/images/display lists; #1123 adds other backend CPU categories. Check shared/weak references and interning before adding totals |
| Renderer and compositor | components/paint/paint_thread.rs; components/shared/paint/rendering_context.rs; dedicated renderer and surfman surfaces | #1123 adds renderer-owned categories. Native swapchains, parked/retiring surfaces, SWGL backing and driver remain unresolved; count backing allocations not handles |
| Images | components/net/image_cache.rs memory_reports; process-global decoded/completed counters | Split compressed, decoded, animated, pinned, in-flight, SVG and upload copies. Existing 128 MiB per-pipeline completed, 384 MiB global completed, and default 128 MiB resident decoded budget overlap; these are policy thresholds, not measured allocation or process caps |
| Fonts | components/fonts/system_font_service.rs; layout font context; WebRender | Attribute native library allocation, glyph/atlas backing and shared font data separately; avoid re-counting handles |
| Network | components/net/resource_thread.rs and http_loader.rs memory_reports | HTTP cache and HSTS/public suffix covered; transport/TLS/IPC and transient body/disk buffers require separate owners. No claim that completed cache work explains the residual |
| Allocator / OS | components/profile/system_reporter.rs; components/allocator/lib.rs | Windows System allocator: heap_allocated=0, purge no-op, heap_reports empty in original. Linux mallinfo signed field overflow at heavy workloads still possible; jemalloc allocated/active/mapped are not RSS. Need allocation stacks, committed/resident maps, metadata and fragmentation |
| GPU driver | WebRender logical texture sizes are not driver-resident bytes | Measure WDDM dedicated/shared GPU residency separately; attribute CPU-side driver allocation only where present in process RSS |
| Shell/startup | External process tree sampler | Empty window/no-document vs blank-document baseline, libraries, thread stacks, shell state, renderer initialization, JS runtime, font/network startup; include measurement overhead and unexplained remainder |

## Measurement correctness hazards

- ReportKind tags are not a trustworthy allocator ledger on all platforms: Windows Rust allocations use System, even for leaves named ExplicitJemallocHeapSize. Some Rust-backed image/font measurements use ExplicitSystemHeapSize.
- perform_memory_report deduplicates pointers only within its traversal/thread. Cross-thread/process ownership must be resolved explicitly; do not add parent and descendant leaves, aliases, logical counters or totals from repeated paths.
- #1116 avoids fatal unknown unregister, #1119 skips contended AtomicRefCell contents, #1121 avoids hazardous JS borrow reentrancy. They improve safety, not completeness.
- components/profile/mem.rs dispatches reporters and waits up to 20 seconds per response, but a failed/absent reporter is omitted from returned data. It is not a process-wide absolute deadline. components/shared/profile/mem.rs uses unwrap on request/response sends; late response or dead receiver needs an explicit lifecycle review. Record expected, responded, timed-out and failed identities; missing is not zero.
- Failed CollectServoSizes can return before the normal TLS cleanup. Treat the JS report as missing on failure and review cleanup without changing GC policy.
- Original Windows system reporter omits resident/private commit. Linux PSS is read in KiB but reported as bytes. #1122 addresses those OS anchors, not allocation attribution.
- SWGL rendering_context has an explicitly documented intentionally retained old backing buffer on resize, width * height * 4 bytes per resize. This is a real conditional design debt, not evidence that the Windows benchmark used SWGL or resized. For illustration only: 1920x1080 RGBA8 is 7.91 MiB; 3840x2160 is 31.64 MiB. 20 old 4K buffers are 632.8 MiB. Verify backend and actual resize count.
- Prior Linux animated image audits inc-222/inc-231 demonstrate a historical image-retention mechanism and mitigation on a different fixture/build. Not transferable as an allocation estimate for this GitHub run.

## Draft instrumentation PRs

- https://github.com/baigojahanzaib/servo/pull/1122 — Windows WorkingSetSize, PrivateUsage, PeakWorkingSetSize and checked Linux PSS bytes. Includes parser and platform smoke tests; no tests executed here. These are non-additive anchors.
- https://github.com/baigojahanzaib/servo/pull/1123 — WebRender backend categories plus renderer-owner report with bounded paint-thread reply wait; keeps texture/PBO logical sizes non-explicit. Does not measure native swapchains, SWGL backing, native driver memory or all interning. A missing renderer invalidates the renderer aggregate; existing backend request is still synchronous. No native compile/test here. Validate inline and threaded renderer paths and missing-reply behavior.

## Native capture protocol (proposed gate)

1. Record exact Feather and Servo SHAs (including separately validated instrumentation), release flags, allocator, OS, RAM, GPU/driver, GL backend, viewport/DPR, SP mode, URL and redirect outcome, authentication state, profile/cache state. Use identical fresh profiles for each cold replicate. Keep the original benchmark as a historical reference; do not silently replace it with results from a different binary.
2. Capture at least five fresh-process replicates of blank tab and GitHub. Use a fixed 60-second settle then 60-second sampling at 1-second intervals, or the exact original settling protocol when available. Record navigation completion, steady-state slope and missing samples. Keep five-heavy-tabs as a separate scaling check. Measure a same-process blank -> GitHub -> blank cycle as a separate experiment.
3. Existing shell sampler: tests/memory-attribution/sample_process_tree.py --pid PID --label LABEL --seconds 60 --interval 1 --output NEW.jsonl. Verify command options against checkout. Capture process IDs and raw byte units; retain original JSONL. Request Servo::create_memory_report through the existing diagnostics integration (verify shell route, do not assume a CLI). For every report, store timestamps, reporter identities/completeness, PID, pipeline identity where available, leaf path, kind, raw bytes and ownership domain. Record RSS/commit immediately before and after; quantify traversal overhead. No forced GC or purge in the baseline.
4. For Windows capture private commit, working set, region types and resident private/mapped pages with VMMap/ETW/WPA as supported by lane; allocation stacks for unexplained private regions and WDDM shared/dedicated GPU residency. For Linux capture smaps/smaps_rollup and allocator stats in bytes, including resident and metadata where supported. Native mapping and allocation evidence are needed to convert logical heap sizes into physical-residency attribution. Linux is complementary, not proof of the exact Windows composition.
5. Run controlled diagnostics separately: forced JS GC (then supported allocator purge), navigate blank/close, fixed-viewport vs resized, one renderer/backend change, synthetic JS/DOM/style/image/font/network workloads. Capture before/after plus 60s retention. No change of cache defaults or rendering quality until a consumer is measured. Optional allocation tracking with UNTRACKED_LOG_FILE is a separate, potentially perturbing build; do not use its process total as the uninstrumented baseline.
6. Maintain two ledgers. First: committed allocation ownership (private committed bytes only, no decommitted reservations, aliases or GPU-only allocations). Second: resident physical ownership (verified resident regions). Report dedicated/shared GPU residency as a separate axis; it is not additive to CPU RSS. Reconcile per PID and capture, with explicit residual, then compute replicate medians. Never subtract logical malloc_size_of values from RSS and call the remainder allocator overhead. Signed residual, time skew, shared pages and sampling overhead must remain visible.
7. Proposed acceptance: same-snapshot resident-accounting unexplained gap <= max(5% of RSS, 32 MiB), or explicitly name and quantify why that cannot be achieved. Reporter failures or contention must be declared. Rank actual reductions by measured bytes retained and independently verified avoidability. Include negative results.

## Priority order for investigation (not a measured size ranking)

1. Native renderer/driver/anonymous backing and unassigned private allocation: broad blind spot, conditional surface scale above; distinguish inherent live backing from obsolete or duplicated resources.
2. SpiderMonkey live vs unused GC arenas and C++ heap, detached globals and native allocation retention: live page data is necessary; unused capacity is not automatically waste. Quantify after controlled GC.
3. Allocator retention, fragmentation, thread stacks and startup cost: Windows no-op purge is not proof of a leak. Region-level evidence required.
4. Layout and Stylo/DOM overlap: count nodes, styles, boxes and fragments, distinguish unavoidable page semantics from duplicate representations.
5. Images and fonts: existing budget and prior cache work are not sufficient to prove savings; measure independent resident copies before revisiting policy.
6. Network/transient buffers and shell services: verify retained vs temporary buffers and empty-window fixed floor.

No per-subsystem MB estimate or savings claim is defensible without the capture. The 3301 MB scenario delta is the scale of the question, not a savings budget. No optimization has been applied. Quantitative deliverable remains OPEN.
