# Increment 491 — Image ownership, guarded Stylo payloads and capture validation

Status: PARTIAL / NATIVE MEASUREMENT BLOCKED. Continues draft audit increments inc-489 and inc-490. Inspected Servo feather-engine 6cc16f4c646516ec06110f64bb3830f9d24e419b and Feather main dd3eea7b445353d16f48a48f0640e595c9f13f6f. No merge, no upstream filing, no eviction/GC policy changes.

Original Windows RSS medians: blank 405 reported MB, GitHub 3706 reported MB, five heavy tabs 7697 reported MB. No new native samples. The entire 405/3706 remains unassigned to independently measured resident owner buckets. Do not extrapolate historical Cluely results or policy thresholds.

## Executed evidence — capture validator

Feather draft #935: https://github.com/baigojahanzaib/feather/pull/935
File tests/memory-attribution/reconcile_reports.py; Python 3.13.5 py_compile and 12 synthetic assertions passed in authoring container. Uploaded Git blob bfc4cb584a3e1b6e4e093d08a9cf2d435de4192e matches tested bytes. This is a tool test, NOT a browser benchmark.

Reads raw [memreport-json] lines from Feather #934 and sample_process_tree.py JSONL. Checks reporter statuses/counts, stable observed process identity (PID and creation time) throughout the bracket, matching engine/OS PIDs, and <=2s external timestamp skew by default. Incomplete or additional support processes require review, not silent exclusion. Groups logical explicit report leaves by candidate owner, excludes non-explicit counters, decommitted GC and the layout display-list literal zero. Keeps logical and OS ledgers separate; resident_decomposition deliberately null. Does not assume every received reporter is exhaustive; missing per-runtime groups on multi-document workers can still escape this coarse structural check. Structural match is not ownership reconciliation. Future refinement: attach identity to every leaf at collection source, verify all required per-runtime counters, measure time skew within collection, retain per-region evidence, audit duplicates and dynamic aliases. Some reporters can use unknown allocation domains; grouping is based on path and not proof of disjoint ownership.

Native usage after the individually validated drafts are integrated into a release validation build:
    python tests/memory-attribution/reconcile_reports.py --self-test
    python tests/memory-attribution/reconcile_reports.py --engine-log blank-r1.stderr.log --os-samples blank-r1.jsonl --output blank-r1-attribution.json

Use equivalent heavy-r1 through r5 and blank-r1 through r5 captures, with sampler starting before and ending after selected engine requests. Nonzero exit requires review; raw paths may contain private URLs, use disposable profiles and keep captures private. Additional native OS/driver region evidence remains necessary.

## Image ownership: concrete source findings

components/pixels/lib.rs:
- RasterImage::size_of originally counts only encoded byte Arc and decoded byte Arc. Frame Vec storage and shared Arc<RwLock<DecodedBytes>> allocation are omitted.
- materialize_decoded returns clones of the underlying Arc<Vec<u8>>. evict_decoded removes a ResidentBytes token from the shared residency slot; its Drop decrements the global counter. It does not prove that all other Arc holders have released the bytes.
- webrender_shared_memory_for_frame uses GenericSharedMemory::from_arc_vec for a static raster. components/shared/base/generic_channel/shared_memory.rs preserves the Arc without copy in single-process mode; IPC mode creates an IpcSharedMemory copy. Thus an image may have shared backing in SP or separate physical backing in MP. WR image accounting and cache image accounting can overlap in SP. Animated upload windows copy a subset of frames; RGB -> BGRA conversion allocates a new Vec. Do not assume all uploads duplicate bytes or all uploads share bytes.
- GenericSharedMemory::size_of reports zero for IPC mappings. Physical mapping residency needs independent measurement.
- ResidentBytes derives Clone but construction increments the global logical byte count and Drop decrements it; a direct token clone would be imbalanced. RasterImage's ordinary derived clone shares the Arc<RwLock<DecodedBytes>> rather than cloning the token. No actual direct token clone call was established; latent hazard only, not a proven benchmark cause. No budget behavior changes in this analysis-first pass.
- Decoded token counters measure length, not allocation capacity, residency, driver texture memory or orphaned Arc holders. Counter names in earlier logs are misleading if interpreted as physical bytes.

Servo draft #1130 https://github.com/baigojahanzaib/servo/pull/1130 adds frame Vec and shared residency header measurement, plus non-additive per-cache pending encoded capacity and completed admission charge, and process-global completed charge and decoded token bytes. Global counters repeat per cache; use one observation per PID/time, never sum across documents. Rust fake size callback test checks shared residency counted once and separate clone frame metadata counted per owner. Rust tests not compiled/run.

Native control: compare baseline and instrumented release on local static RGBA image, encoded/decoded animated image, and SVG fixture. Compare SP and MP separately, before/after eviction, navigation and close. Track logical token bytes, image cache, backend images, texture logical size, OS region residency. A token decrease without RSS decrease is not by itself a leak or proof of fragmentation. Identify the remaining Arc holder or native allocation with lifecycle/region evidence.

## Stylo targeted coverage

components/malloc_size_of/lib.rs generic MallocSizeOf for style::shared_lock::Locked<T> returns literal zero. Element.style_attribute is DomRefCell<Option<ServoArc<Locked<PropertyDeclarationBlock>>>> and the declaration block has native Stylo MallocSizeOf. Its nested payload is therefore a concrete source-side gap through this path; other native Stylo traversals can still count some shared allocations.

Servo draft #1131 https://github.com/baigojahanzaib/servo/pull/1131 adds a narrowly guarded helper on vendored Stylo Locked<T> for mutable-lock-backed heap payload. It acquires a real fallible read guard, excludes read-only locks (potential shared-memory backing), and uses the native MallocSizeOf trait. Document reporter separately measures unique inline blocks with an independent pointer set, so original explicit allocation ownership is not altered. Emits a NonExplicitSize observation per document only if all applicable reads succeed; otherwise warns and omits leaf. This is intentionally cross-cutting, not an additive new Stylo owner. The helper test covers normal read, writer contention and read-only exclusion. Rust compilation/tests unrun. Native control: many elements with unique inline declarations versus shared block reuse; document snapshot must be stable and no extra explicit sum claim. Computed styles, full stylesheet/rule graph, layout node data and shared UA data remain unresolved.

## Next gate

Earlier seven drafts still open at start of increment; no lane validation attached. New capture validator is tested in isolation, other PRs require native compilation. Current container confirmed 4 GiB memory limit, no cargo/rustc, no checkout, GitHub DNS unavailable. Do not claim release execution. Detailed SpiderMonkey object/string/script/shape bridge remains open; pinned native stats must be validated against mozjs 0.28.0, not guessed. Next quantitative priority is a matched real Windows blank/GitHub release capture with the raw reporting stack, then residency attribution and measured ranking. Native lane ownership remains with coordinator; no merge requested.
