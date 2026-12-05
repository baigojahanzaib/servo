# Audit increment 304 — external model analysis (Gemini 4 via Antigravity) of the heap-corruption forensics

&agent_misalignment_response_generation
h### 1. Ranking the 4 Confirmed Defects (Likelihood of Being THE `0xc0000374` Source)

`0xc0000374` (`STATUS_HEAP_CORRUPTION`) is triggered when `ntdll` validates Windows heap metadata (`_HEAP_ENTRY` headers, LFH `FreeEntryOffset` / `UserBlocks`, or backend freelist links) and detects corruption. Because `mozjs` and Rust share the Windows process heap (`GetProcessHeap()`), a corrupting write or double-free from JS/C++ corrupts an LFH subsegment or backend chunk that a style-system worker later allocates/frees from. A pure UAF *read* produces garbage data or `0xc0000005` (`STATUS_ACCESS_VIOLATION`), **not** `0xc0000374`.

---

#### Rank 1 (Prime Suspect): Defect 4 
 Background XDR-encode racing with main-thread instantiation on `CompilationStencil`
* **Why #1:** Matches every constraint
construction-era page load timing, scale with script count, victim heap regions packed with JS source/parse artifacts, and the directional `6/6 ALIVE` signal when bytecode caching is disabled (though $0.65^6 \approx 7.5\%$ survival by chance means the clean replication must confirm).
* **Corruption mechanisms (write/free primitives):**
  1. **Shared `JSContext*` / `TempAllocPolicy` (`LifoAlloc`) race (if `EncodeStencil` is passed a `JSContext*`):** `JS::EncodeStencil` allocates scratch state via `TempAllocPolicy` (`cx->tempLifoAlloc()`). Running `EncodeStencil` on a background thread using the main thread's `JSContext*` (or any shared `JSContext*`) while the main thread runs `InstantiateGlobalStencil` / JS execution causes concurrent unsynchronized bump-pointer updates and `BumpChunk` freelist mutations in `LifoAlloc`. Two threads allocate overlapping chunk memory (overwriting adjacent structures/heap headers) or `js_free` (`HeapFree`) the same `BumpChunk` twice
corrupting Windows heap metadata in JS-bearing segments.
  2. **Concurrent `ScriptSource` / `SharedDataContainer` mutation (even with a separate `FrontendContext*`):** `JS::Stencil` (`CompilationStencil`) uses atomic refcounting, which only protects the `Stencil` shell's lifetime, **not** its mutable/runtime-attached sub-objects. Main-thread `InstantiateGlobalStencil` interns `SharedImmutableScriptData` into `JSRuntime::sharedImmutableScriptDataTable()` and attaches `ScriptSource` (`RefPtr<ScriptSource>`), which can subsequently be mutated or queued for SpiderMonkey's internal `SourceCompressionTask` (replacing `Uncompressed` source data
the exact `react-dom` / GitHub JS strings seen in the dump
with `Compressed` data and calling `js_free` on the uncompressed buffer). Concurrent `ScriptSource::xdrEncode` or `SharedData` traversal during/after instantiation can read torn `UniquePtr`/container state, corrupt non-atomic pin/source state, or double-free/UAF-write `TranscodeBuffer` / source buffers in the same Windows heap segment.

---

#### Rank 2 (Conditionally #1-tied if true `JS::OwningCompileOptions`; otherwise Diagnostic): Defect 1 
 Filename `CString` UAF
* **Why #2:** The report calls this a `"UAF read (not itself corrupting)"`. That holds **only if** the worker's `OwningCompileOptions` is a custom non-owning wrapper that never frees `filename_`.
* **Critical distinction & corruption mechanism:**
  * **If the worker holds real `JS::OwningCompileOptions` populated by a shallow copy** (copying the `const char* filename_` pointer instead of calling `OwningCompileOptions::copy()`): `~OwningCompileOptions()` calls `js_free(const_cast<char*>(filename_))` when the worker finishes. Because Rust already dropped `CompileOptionsWrapper` (`CString::drop` 
 `HeapFree` or Rust allocator free), **`~OwningCompileOptions()` executes an immediate double-free or cross-allocator free** on Windows `GetProcessHeap()`. That directly corrupts LFH `FreeEntryOffset` / backend freelist pointers (`0xc0000374`).
  * **If the worker does NOT `js_free(filename_)`:** `ScriptSource::initFromOptions` (`strlen` + `memcpy` into `ScriptSource::filename_`) performs a UAF read of freed Rust `CString` memory. That copies garbage bytes or faults (`0xc0000005`) if `strlen` walks off an unmapped page, rather than corrupting heap metadata. (Also, disabling bytecode cache would not eliminate Defect 1.)

---

#### Rank 3 (Amplifier & Teardown-Race Enabler): Defect 3 
 Detached worker threads (`JoinHandle` dropped)
* **Why #3:** Dropping a `JoinHandle` creates no write primitive by itself, so it is rarely the standalone root write during page-load construction.
* **Corruption mechanism:**
  1. **Unbounded concurrency amplification:** Spawning detached threads per `<script>` on `github.com` creates a parallel storm of workers hitting `mozjs` and the Windows heap concurrently, maximizing the race window for Defects 1 and 4.
  2. **Teardown UAF write:** If any detached compile or XDR-encode worker outlives navigation/loader teardown, `JS_DestroyContext` / `JS_DestroyRuntime`, or `JS_ShutDown()`, the worker writes into freed `FrontendContext` / `JSRuntime` / `ScriptLoader` / callback memory
overwriting Windows heap freelist pointers (`Flink`/`Blink` or LFH metadata) inside freed chunks.

---

#### Rank 4 (Least Likely to Cause `0xc0000374`): Defect 2 
 Zero-copy `SourceText` (`ownsUnits_ = false`)
* **Why #4:** With `SourceOwnership::Borrowed` (`ownsUnits_ = false`), `SourceText` does not free `units_`, and the Rust `String` outlives the worker closure.
* **Corruption mechanism (and why it usually doesn't match `0xc0000374`):**
  * In standard `mozjs`, `CompileGlobalScriptToStencil` with `SourceOwnership::Borrowed` copies the units inside `ScriptSource::assignSource` into a `js_pod_malloc` buffer (which explains why JS source strings populate the Windows system heap in the dump). In that normal path, delazification reads `ScriptSource`'s own copy, not the dropped Rust `String`.
  * Even if a custom fork patch or `sourceIsLazy` setting skipped the copy and left a raw pointer into the dropped Rust `String`, delazification would perform a **UAF read** of freed text
producing JS `SyntaxError`s or `0xc0000005`, not `0xc0000374` heap metadata corruption. (It would only corrupt heap metadata if `ownsUnits_` were wrong or a destructor mistakenly called `js_free` on the Rust buffer.)

---

### 2. Fastest Single Discriminating Experiment

**Enable Windows Full Page Heap on the browser executable (no rebuild required):**
```cmd
gflags.exe /p /enable feather.exe /full
```
*(Or run an MSVC + Rust AddressSanitizer build if Full Page Heap perturbs race timing too much.)*

* **Why this discriminates fastest:** `0xc0000374` in LFH only fires later when an innocent style-system worker hits already-corrupted metadata. Full Page Heap places an unmapped `PAGE_NOACCESS` guard page after every allocation and immediately unmaps freed blocks. The **exact offending thread and instruction** will fault synchronously (`0xc0000005`) on the very first bad access/free:
  * Fault in `EncodeStencil` / `ScriptSource::xdrEncode` / `LifoAlloc` / `SharedImmutableScriptData` 
 **Defect 4 confirmed** (and reveals whether it's a `JSContext` race vs `ScriptSource` race).
  * Fault in `~OwningCompileOptions` (`js_free`) or `ScriptSource::setFilename` (`strlen`) 
 **Defect 1 confirmed**.
  * Fault in `CompileLazyFunction` / `Parser` reading source units 
 **Defect 2 confirmed**.
  * Fault in a worker touching torn-down `JSRuntime` / loader state 
 **Defect 3 confirmed**.

*(Note: If Full Page Heap slows allocation enough to mask the 35% race after ~15
20 loads, the fastest code-level A/B discriminator
alongside finishing the bytecode-cache-disabled replication
is **keeping bytecode caching ON while moving `EncodeStencil` to run synchronously on the compile worker before handing the `Stencil` to the main thread for `InstantiateGlobalStencil`**. That leaves Defects 1, 2, compile-side 3, and XDR encode/decode active while isolating only the Defect 4 concurrency race.)*

---

### 3. Classic `mozjs` Embedding Concurrency Rules Being Violated / Missed

1. **`JSContext*` vs `JS::FrontendContext*` thread affinity:**
   * A `JSContext*` is strictly bound to its single owning OS thread (`JSRuntime` is single-threaded for all `JSContext` operations; you cannot pass the main-thread `JSContext*` to a worker or create secondary `JSContext`s on worker threads in the same runtime).
   * Off-thread `CompileGlobalScriptToStencil`, `EncodeStencil`, and `DecodeStencil` must use **`JS::FrontendContext*`** (`JS::NewFrontendContext()`), and each `FrontendContext` instance itself is **single-threaded** (one per worker/task, never shared across threads).
2. **`JS::OwningCompileOptions` ownership semantics:**
   * `JS::CompileOptions` (`ReadOnlyCompileOptions`) is a non-owning view of `filename_`, `introducerFilename_`, and `sourceMapURL_`.
   * Crossing threads requires `OwningCompileOptions::copy(cx_or_fc, opts)` so `OwningCompileOptions` owns `js_pod_malloc`'d copies that match `~OwningCompileOptions()`'s `js_free()` calls. Shallow-copying pointers into `OwningCompileOptions` breaks `js_malloc`/`js_free` pairing.
3. **Stencil lifecycle vs `ScriptSource` / `HelperThread` / `ExtensibleCompilationStencil`:**
   * `InstantiateGlobalStencil` **must** run on the `JSContext*` main thread inside an active Realm (`JSAutoRealm`), and transitions the script into runtime-owned state (`ScriptSourceObject`, `SharedImmutableScriptDataTable`, potential `SourceCompressionTask` on SpiderMonkey's internal helper threads).
   * `JS::EncodeStencil` must not race with `InstantiateGlobalStencil` (or `ExtensibleCompilationStencil` / delazification merging) on the same `Stencil`/`ScriptSource`.
4. **XDR encode/decode option & buffer contracts:**
   * `DecodeStencil` and `InstantiateGlobalStencil` require matching `CompileOptions` flags (`discardSource`, `sourceIsLazy`, `asmJSOption`, `isRunOnce`, `noScriptRval`, `selfHostingMode`), must check `JS::TranscodeResult` (corrupted/truncated cache entries or `Failure_BadBuildId` must be rejected cleanly), and `JS::TranscodeBuffer` (`js::SystemAllocPolicy`) must be freed by C++ (`mozjs`), not across FFI by Rust's allocator.
5. **Global initialization / `JS_ShutDown()` ordering:**
   * `FrontendContext` operations read SpiderMonkey's process-global tables (atoms, static strings, well-known symbols, mutexes) initialized by `JS_Init()` and destroyed in `JS_ShutDown()`. Every worker holding or using a `FrontendContext` must exit and destroy its `FrontendContext` **before** `JS_ShutDown()`.
6. **Strict `js_malloc`/`js_free` vs Rust allocator separation:**
   * Even when both sides happen to target Windows `HeapAlloc`, Rust (`Box`/`String`/`CString`) and `mozjs` (`OwningCompileOptions`, `SourceText`, `TranscodeBuffer`, `SourceHook`) must never free each other's pointers; switching either allocator via build flags turns any hidden mismatch into an instant `0xc0000374`.

---

### 4. Minimal Correct Fix Architecture (Assuming Defects 1
4 Are All Real)

1. **Eliminate cross-thread `CompileOptions` pointer borrowing (Defect 1):**
   * Pass plain owned Rust metadata (`filename: CString`, line/column/flags) by value into the compile worker closure.
   * On the worker thread, construct `JS::OwningCompileOptions` and populate it via `OwningCompileOptions::copy()` / `setFileAndLine()` **while the moved `CString` is alive on that worker**, so `OwningCompileOptions` holds its own `js_pod_malloc`'d filename buffer and `~OwningCompileOptions()` frees only what `mozjs` allocated.
2. **Enforce copied `ScriptSource` retention with `Borrowed` `SourceText` (Defect 2):**
   * Keep `SourceOwnership::Borrowed` (`ownsUnits_ = false`) in `transform_str_to_source_text`, keeping the owned Rust `String` alive until `CompileGlobalScriptToStencil` returns.
   * Explicitly verify/enforce that `CompileOptions` does **not** enable `sourceIsLazy` or `discardSource` without an embedder `SourceHook`, guaranteeing `ScriptSource::assignSource` copies the source bytes into `mozjs`-managed `ScriptSource` memory before the worker drops the Rust `String` (preserving safe delazification).
3. **Replace detached threads with a bounded, joined worker pool (Defect 3):**
   * Remove all detached `std::thread::spawn` calls. Use a bounded engine worker pool where each worker thread owns a thread-local `JS::FrontendContext*`.
   * Track in-flight tasks via cancellation/join handles on loader teardown, and **drain/join all pool workers and destroy all `FrontendContext`s before `JS_DestroyRuntime` / `JS_ShutDown()`**.
4. **Serialize XDR encoding before main-thread instantiation on the compile worker (Defect 4):**
   * Run compilation and XDR encoding **sequentially inside the same worker task** using the worker's own `FrontendContext*` (never a `JSContext*`):
     1. `stencil = JS::CompileGlobalScriptToStencil(fc, owningOpts, sourceText)`
     2. If bytecode caching applies: `JS::EncodeStencil(fc, stencil, transcodeBuffer)` immediately on the worker while `stencil` and `ScriptSource` are exclusively owned and untouched by `JSRuntime` or `SourceCompressionTask`.
     3. Copy `transcodeBuffer` into a Rust `Vec<u8>` (dropping `TranscodeBuffer` on the C++ side) and dispatch the plain `Vec<u8>` to an async cache-writer task that never touches `Stencil`, `FrontendContext`, or `JSContext`.
     4. Send `stencil` to the main thread, where `JS::InstantiateGlobalStencil(cx, instOpts, stencil)` runs inside `JSAutoRealm` with no concurrent readers or writers.
Absence of a local workspace restricts inspection to theoretical analysis of the provided crash signature. Heap corruption error code points toward memory mismanagement within the engine boundary, specifically involving off-thread compilation and bytecode cache serialization. Hypothesis centers on unsafe pointer aliasing or double-frees during cross-language data exchanges, requiring deeper scrutiny of FFI safety invariants.

Windows heap corruption error points toward a shared allocator failure where concurrent style-system workers trigger metadata validation crashes during high-frequency allocation phases. Initial assumption pointed exclusively to FFI memory management, but high crash frequency on worker threads suggests heap chunk interleaving or unsafe cross-thread block reuse rather than isolated double-frees.

Bytecode cache disablement shifts the survival rate, though sample size variance leaves timing coincidence open. Heap inspection indicates adjacent buffer corruption originating from either script text serialization boundaries, out-of-bounds pointer writes, or cross-thread allocations mutating shared metadata blocks. Concurrent background encoding processes accessing compilation structures without synchronization remain prime candidates for triggering these metadata faults.

Concurrency traces reveal atomic reference counting on compilation stencils, yet internal synchronization remains unverified. `ScriptSource` mutations during global instantiation and off-thread compression potentially bypass thread-safety invariants, making shared text buffers and compression flags prime suspects for concurrent memory corruption.

Shared ownership of compilation stencils and stencil internal data containers suggests concurrent access risks within `SharedImmutableScriptData` management. Unsafe borrowed source ownership bypassing deep copies during stencil instantiation might trigger cross-thread mutation faults, though refcount atomicity complicates the concurrency vector.

Background serialization via XDR encoding functions executed concurrently on worker threads may introduce severe race conditions. Passing a thread-unsafe context or shared compilation state directly across thread boundaries risks catastrophic memory corruption of temporary allocators and runtime metadata.

`ScriptSource` field mutations during background XDR encoding create use-after-free exposure via uncoordinated compression tasks. Concurrently invoking `TempAllocPolicy` via `EncodeStencil` on shared compilation contexts violates thread-safety invariants, corrupting bump-pointer chunks and triggering heap destruction.

Zero-copy source text borrowing via Rust string buffers leaves `ownsUnits_` disabled, threatening lifetime safety if delazification retains access beyond closure boundaries. Interleaved script text fragments populating the corrupted heap indicate that uncoordinated source retention during compilation and cross-thread serialization violates thread isolation guarantees.

Source text assignment using borrowed ownership avoids immediate buffer copies, transferring raw pointers directly into the compilation metadata. If background parsing retains references to these borrowed characters beyond their synchronous lifetime, downstream delazification accesses freed memory and triggers heap corruption.

Evaluating whether `ScriptSource` duplicates borrowed character buffers internally or retains raw pointers beyond Rust closure boundaries. Delazification-time access to freed memory remains plausible if internal allocation policies omit deep copies for borrowed units during background stencil compilation.

Delazification tasks trigger deferred parsing from `ScriptSource`, raising lifetime safety concerns regarding borrowed Rust string buffers. If deferred execution attempts to read source text after the underlying string allocation drops, memory access violations occur, though read-only use-after-free fails to explain heap corruption signatures unless double-free behaviors accompany allocator mismatches during ownership handoff.

The Windows heap corruption exception specifically points to metadata validation failures, including out-of-bounds writes, heap buffer overflows, or use-after-free write primitives altering chunk headers. Investigating whether concurrent cross-thread allocations or double-free scenarios triggered by allocator mismatches explain the crash signature.

Filename storage relying on non-owning raw pointers during worker compilation introduces a classic use-after-free window. If the originating Rust-side wrapper drops prior to worker completion, the dangling pointer triggers unsafe memory accesses. Concurrently evaluating whether this shallow pointer copy mechanism directly accounts for the heap destruction signatures.

`OwningCompileOptions` destructor invoking `js_free` on borrowed filename strings directly exposes a double-free vulnerability. Since `CompileOptionsWrapper` releases the underlying `CString` buffer on the main thread, the subsequent engine cleanup frees the identical pointer. Allocator header destruction from this double-free perfectly explains the target heap corruption signature.

Exaiming the compile options wrapper layout reveals a critical distinction regarding the filename pointer. If the background worker's compilation structure executes a destructor invoking a native memory release on a raw buffer already dropped by the originating language runtime, allocator header destruction occurs. This dual-free scenario on Windows heap managers directly triggers the observed corruption exception codes.

`SourceOwnership::Borrowed` configuration forces SpiderMonkey to copy source bytes into a managed buffer during initial compilation, averting raw lifetime hazards. However, deferred parsing routines reading these text buffers during later execution phases still require verification to ensure internal copy lifespans outlast the primary script container.

`ScriptSource` duplication behaviors confirm text copying into managed heaps during worker compilation, which accounts for heap dumps containing JavaScript source fragments. While deferred function parsing still risks use-after-free reads if buffer lifespans expire prematurely, read violations alone fail to explain deterministic heap metadata corruption exceptions. Allocator boundary violations, specifically mismatched deallocations across language runtimes, remain the primary suspect for triggering structured heap destructions.

Detached compilation workers racing against process or runtime teardown invoke operations on destroyed execution contexts. Unawaited thread completion during page navigation triggers critical use-after-free conditions on runtime singletons, aligning with observed high-failure rates under heavy script workloads.

Detached thread lifecycles spawned without proper join synchronization amplify existing race conditions by allowing background tasks to execute concurrently with runtime teardown. Unbounded thread creation during high-volume script loads significantly widens the window for cross-thread allocation conflicts and global state violations, though premature termination races remain more directly tied to heap corruption than background thread longevity alone.

Background XDR-encode tasks reading compilation stencils concurrently with main-thread instantiation represent the prime suspect. ScriptSource mutations during off-thread compression modify shared fields without adequate synchronization, directly aligning with heap regions densely populated by JavaScript source text artifacts.

`ScriptSource` compression swaps and frees uncompressed source buffers while background threads execute XDR encoding without synchronization. Passing a main-thread compilation context directly across thread boundaries violates single-threaded constraints and risks catastrophic memory corruption during temporary allocations.

Concurrent background stencil encoding shares `JSContext` bump-pointer allocators, leading to overlapping allocations and double-free exceptions in heap chunks. Shared data structures accessed across threads during instantiation trigger unsafe metadata mutations.

Interning shared script data into the runtime hash table during instantiation introduces concurrent mutation risks. Non-atomic container updates within shared compilation stencils clash with off-thread encoding processes, creating race conditions and torn pointer reads.

System allocator mixing across language boundaries creates shared heap contention where concurrent allocations from engine allocators land in identical Windows low-fragmentation heap buckets. Out-of-bounds writes or metadata overwrites within temporary allocator chunks immediately corrupt adjacent frontend compilation structures, triggering critical heap validation exceptions. Thread affinity rules governing context ownership during off-thread compilation enforce strict single-threaded access, making cross-thread stencil operations a direct violation of safety invariants.

Thread affinity rules enforce strict single-threaded access to execution contexts, prohibiting shared usage across worker boundaries. `CompileGlobalScriptToStencil` using `FrontendContext` is explicitly designed for embedder-owned threads, provided the frontend context instance remains isolated per thread and respects global lifecycle boundaries.

Evaluating API boundaries reveals potential threading violations if stencil instantiation or XDR serialization routines execute on workers without context isolation. Investigating whether `InstantiateGlobalStencil` or background XDR operations bypass thread-affinity invariants for the underlying compilation stencils.

`CompilationStencil` instances maintain `RefPtr` structures that are not inherently thread-safe during concurrent delazification or table merging. Background XDR encoding operating on these stencils concurrently with runtime mutations
such as source compression, source URL mapping, or metadata updates triggered during script instantiation
introduces severe data races on shared `ScriptSource` fields. Serializing these encoding tasks requires strict coordination against SpiderMonkey internal helper threads and parser state modifications.

Source compression synchronization relies on mutex guards, yet unprotected fields or unsafe off-thread compile configurations can still trigger data races. Scrutinizing compile options copy rules reveals that a shallow C++ copy into owning compile wrappers improperly duplicates non-owning string views. Releasing these unowned pointers during destructor cleanup triggers a double-free on allocator headers, explaining the Windows heap corruption signature.

Source text initialization via borrowed wrappers hands raw character pointers directly to the engine without guaranteeing allocator compatibility. Mixing Rust string allocations with engine deallocators induces catastrophic cross-allocator heap corruption exceptions. Global runtime initialization must also outlive all background compilation workers to prevent concurrent destruction of shared static property tables and parser atoms.

`FrontendContext` usages requiring runtime access demand strict alignment with `JSContext` affinity rules. Mismatched compilation options during XDR serialization or stenciling can invalidate build IDs and trigger context validation faults.

Decoding operations over cached byte streams require validating transcode results against malformed or truncated payloads. Stored cache corruption from prior aborted runs or uncoordinated concurrent disk writes can inject invalid data into stencil decoding paths. Memory allocators mapping through standard runtime entry points on Windows manage native heaps directly, raising cross-allocator boundaries during language boundary crossings.

Shared process heap allocation across language boundaries creates catastrophic vulnerability if Rust and native runtimes mix allocator layers. Cross-language pointer deallocations or concurrent off-thread stencil operations corrupt Windows low-fragmentation heap structures, aligning with the observed validation faults.

Bytecode cache disablement eliminates XDR pathways while retaining off-thread compilation, pointing suspicion directly toward serialization paths. Concurrent background XDR routines executing on shared compilation contexts trigger pointer bumps and chunk linked-list races in temporary allocators. This creates overlapping allocations and double-free exceptions, corrupting system heap metadata structures and triggering validation failures during high-frequency page loads.

Concurrent stencil instantiation and background XDR encoding create severe race conditions on shared compilation metadata containers and source buffers. Off-thread source compression tasks concurrently deallocate or replace uncompressed source buffers while encoding threads traverse internal pointers, leading to torn reads and heap corruption. Non-atomic state transitions during global script interning violate runtime thread-safety invariants, directly triggering memory validation faults.

Compile options wrapper implementation details reveal that a shallow copy of non-owning string views into `OwningCompileOptions` causes destructor conflicts. Main-thread deallocation of the underlying string buffer followed by worker destructor execution invokes `js_free` on the same address. This allocator double-free across language boundaries shatters heap chunk metadata structures, generating the fatal validation exception.

Cross-allocator double-free scenarios corrupt heap chunk bitmaps, causing subsequent worker allocations to fault during metadata validation. Dropping thread join handles removes lifecycle synchronization, allowing detached compilation workers to race against runtime teardown and trigger uncontrolled memory corruption under heavy script workloads.

Background threads racing against runtime teardown execute post-destruction writes on shared contexts, matching use-after-free heap corruptions. Zero-copy source text configurations safely duplicate character buffers internally during initial compilation, ruling out buffer lifetime expiration as the primary driver of heap destruction.

Source text copying behavior confirms managed heap allocations during compilation, ruling out direct lifetime expiration of borrowed buffers as a cause of heap metadata corruption. Discriminatory testing must isolate concurrent XDR encoding tasks from background stencil instantiation to confirm whether thread-safety violations during background compression trigger the allocator failures.

Standard heap diagnostics defer failure detection to victim threads via heap validation exceptions, obscuring the original corruptor. Enabling full page heap protection or address sanitization unmaps freed chunks instantly, forcing immediate memory access violations on the offending thread. This diagnostic strategy pinpoints the exact call stack for concurrent serialization races or double-free scenarios rather than trailing allocator crashes.

Page heap instrumentation introduces timing overhead that can mask concurrency bugs, whereas sanitizer runtimes require uniform binary-wide instrumentation to avoid missing boundary crossings. Zero-recompilation heap validation flags preserve exact build binaries while instantly unmapping freed regions upon corruption. Isolating synchronous XDR serialization from background tasks will definitively separate race conditions from double-free signatures.

Isolating the concurrent serialization race requires synchronizing off-thread tasks. Serializing stencil encoding before instantiation with bytecode caching enabled targets the serialization race specifically without disabling caching entirely. Universal heap diagnostics provide an alternative zero-code path, though concurrency timing variations can occasionally mask race conditions.

Context safety rules require strict single-thread affinity for runtime pointers, prohibiting shared usage of compilation contexts across worker boundaries. Investigating whether background serialization routines bypass these frontend context invariants by passing main-thread execution state off-thread.

Passing execution context pointers directly to worker threads induces immediate races on temporary lifo allocator states and error handlers. Shallow copying compilation options without proper allocation routines triggers allocator double-frees and cross-heap corruption during structure destruction. Concurrently executing background encoding and script instantiation phases introduces race conditions on shared compilation stencils and runtime metadata interning tables.

Concurrent serialization tasks racing against stencil instantiation and source compression violate core lifecycle invariants. XDR encoding routines require immutable, finalized stencils and unmutated script sources, making concurrent off-thread modifications unsafe. Transcode buffers returned across language boundaries must also be managed by engine allocators to prevent cross-heap corruption.

Realm context boundaries and strict compilation option matching are required during global stencil instantiation. Source hook invocations triggered during lazy source loading require careful allocator pairing to prevent cross-heap corruption when crossing language boundaries. Mixed allocator runtimes between native engine allocators and host language allocators will trigger fatal validation exceptions upon destructor execution. Detached worker threads holding execution contexts during shutdown amplify these race conditions.

Background worker threads executing compilation stencils and XDR serialization routines must complete and join prior to engine runtime shutdown to prevent data races against global atom table teardown. Passing shallow-copied compilation options across thread boundaries exposes non-owning string pointers to premature main-thread destruction, leading to allocator double-frees. Ensuring workers construct their own owned compile options using isolated string buffers eliminates cross-thread lifetime hazards and runtime teardown collisions.

Enforcing strict thread-local `FrontendContext` allocation and verified source copying during compilation eliminates lifetime hazards. Replacing detached threads with a bounded, joined worker pool prevents race conditions against runtime teardown and guarantees memory safety during cross-language handoffs.

Executing compile and XDR serialization tasks sequentially on the worker thread ensures exclusive access before handing stencils to the main thread. Implementing strict task joining before runtime destruction prevents background threads from racing against engine teardown.

h### 1. Ranking the 4 Confirmed Defects (Likelihood of Being THE `0xc0000374` Source)

`0xc0000374` (`STATUS_HEAP_CORRUPTION`) is triggered when `ntdll` validates Windows heap metadata (`_HEAP_ENTRY` headers, LFH `FreeEntryOffset` / `UserBlocks`, or backend freelist links) and detects corruption. Because `mozjs` and Rust share the Windows process heap (`GetProcessHeap()`), a corrupting write or double-free from JS/C++ corrupts an LFH subsegment or backend chunk that a style-system worker later allocates/frees from. A pure UAF *read* produces garbage data or `0xc0000005` (`STATUS_ACCESS_VIOLATION`), **not** `0xc0000374`.

---

#### Rank 1 (Prime Suspect): Defect 4 
 Background XDR-encode racing with main-thread instantiation on `CompilationStencil`
* **Why #1:** Matches every constraint
construction-era page load timing, scale with script count, victim heap regions packed with JS source/parse artifacts, and the directional `6/6 ALIVE` signal when bytecode caching is disabled (though $0.65^6 \approx 7.5\%$ survival by chance means the clean replication must confirm).
* **Corruption mechanisms (write/free primitives):**
  1. **Shared `JSContext*` / `TempAllocPolicy` (`LifoAlloc`) race (if `EncodeStencil` is passed a `JSContext*`):** `JS::EncodeStencil` allocates scratch state via `TempAllocPolicy` (`cx->tempLifoAlloc()`). Running `EncodeStencil` on a background thread using the main thread's `JSContext*` (or any shared `JSContext*`) while the main thread runs `InstantiateGlobalStencil` / JS execution causes concurrent unsynchronized bump-pointer updates and `BumpChunk` freelist mutations in `LifoAlloc`. Two threads allocate overlapping chunk memory (overwriting adjacent structures/heap headers) or `js_free` (`HeapFree`) the same `BumpChunk` twice
corrupting Windows heap metadata in JS-bearing segments.
  2. **Concurrent `ScriptSource` / `SharedDataContainer` mutation (even with a separate `FrontendContext*`):** `JS::Stencil` (`CompilationStencil`) uses atomic refcounting, which only protects the `Stencil` shell's lifetime, **not** its mutable/runtime-attached sub-objects. Main-thread `InstantiateGlobalStencil` interns `SharedImmutableScriptData` into `JSRuntime::sharedImmutableScriptDataTable()` and attaches `ScriptSource` (`RefPtr<ScriptSource>`), which can subsequently be mutated or queued for SpiderMonkey's internal `SourceCompressionTask` (replacing `Uncompressed` source data
the exact `react-dom` / GitHub JS strings seen in the dump
with `Compressed` data and calling `js_free` on the uncompressed buffer). Concurrent `ScriptSource::xdrEncode` or `SharedData` traversal during/after instantiation can read torn `UniquePtr`/container state, corrupt non-atomic pin/source state, or double-free/UAF-write `TranscodeBuffer` / source buffers in the same Windows heap segment.

---

#### Rank 2 (Conditionally #1-tied if true `JS::OwningCompileOptions`; otherwise Diagnostic): Defect 1 
 Filename `CString` UAF
* **Why #2:** The report calls this a `"UAF read (not itself corrupting)"`. That holds **only if** the worker's `OwningCompileOptions` is a custom non-owning wrapper that never frees `filename_`.
* **Critical distinction & corruption mechanism:**
  * **If the worker holds real `JS::OwningCompileOptions` populated by a shallow copy** (copying the `const char* filename_` pointer instead of calling `OwningCompileOptions::copy()`): `~OwningCompileOptions()` calls `js_free(const_cast<char*>(filename_))` when the worker finishes. Because Rust already dropped `CompileOptionsWrapper` (`CString::drop` 
 `HeapFree` or Rust allocator free), **`~OwningCompileOptions()` executes an immediate double-free or cross-allocator free** on Windows `GetProcessHeap()`. That directly corrupts LFH `FreeEntryOffset` / backend freelist pointers (`0xc0000374`).
  * **If the worker does NOT `js_free(filename_)`:** `ScriptSource::initFromOptions` (`strlen` + `memcpy` into `ScriptSource::filename_`) performs a UAF read of freed Rust `CString` memory. That copies garbage bytes or faults (`0xc0000005`) if `strlen` walks off an unmapped page, rather than corrupting heap metadata. (Also, disabling bytecode cache would not eliminate Defect 1.)

---

#### Rank 3 (Amplifier & Teardown-Race Enabler): Defect 3 
 Detached worker threads (`JoinHandle` dropped)
* **Why #3:** Dropping a `JoinHandle` creates no write primitive by itself, so it is rarely the standalone root write during page-load construction.
* **Corruption mechanism:**
  1. **Unbounded concurrency amplification:** Spawning detached threads per `<script>` on `github.com` creates a parallel storm of workers hitting `mozjs` and the Windows heap concurrently, maximizing the race window for Defects 1 and 4.
  2. **Teardown UAF write:** If any detached compile or XDR-encode worker outlives navigation/loader teardown, `JS_DestroyContext` / `JS_DestroyRuntime`, or `JS_ShutDown()`, the worker writes into freed `FrontendContext` / `JSRuntime` / `ScriptLoader` / callback memory
overwriting Windows heap freelist pointers (`Flink`/`Blink` or LFH metadata) inside freed chunks.

---

#### Rank 4 (Least Likely to Cause `0xc0000374`): Defect 2 
 Zero-copy `SourceText` (`ownsUnits_ = false`)
* **Why #4:** With `SourceOwnership::Borrowed` (`ownsUnits_ = false`), `SourceText` does not free `units_`, and the Rust `String` outlives the worker closure.
* **Corruption mechanism (and why it usually doesn't match `0xc0000374`):**
  * In standard `mozjs`, `CompileGlobalScriptToStencil` with `SourceOwnership::Borrowed` copies the units inside `ScriptSource::assignSource` into a `js_pod_malloc` buffer (which explains why JS source strings populate the Windows system heap in the dump). In that normal path, delazification reads `ScriptSource`'s own copy, not the dropped Rust `String`.
  * Even if a custom fork patch or `sourceIsLazy` setting skipped the copy and left a raw pointer into the dropped Rust `String`, delazification would perform a **UAF read** of freed text
producing JS `SyntaxError`s or `0xc0000005`, not `0xc0000374` heap metadata corruption. (It would only corrupt heap metadata if `ownsUnits_` were wrong or a destructor mistakenly called `js_free` on the Rust buffer.)

---

### 2. Fastest Single Discriminating Experiment

**Enable Windows Full Page Heap on the browser executable (no rebuild required):**
```cmd
gflags.exe /p /enable feather.exe /full
```
*(Or run an MSVC + Rust AddressSanitizer build if Full Page Heap perturbs race timing too much.)*

* **Why this discriminates fastest:** `0xc0000374` in LFH only fires later when an innocent style-system worker hits already-corrupted metadata. Full Page Heap places an unmapped `PAGE_NOACCESS` guard page after every allocation and immediately unmaps freed blocks. The **exact offending thread and instruction** will fault synchronously (`0xc0000005`) on the very first bad access/free:
  * Fault in `EncodeStencil` / `ScriptSource::xdrEncode` / `LifoAlloc` / `SharedImmutableScriptData` 
 **Defect 4 confirmed** (and reveals whether it's a `JSContext` race vs `ScriptSource` race).
  * Fault in `~OwningCompileOptions` (`js_free`) or `ScriptSource::setFilename` (`strlen`) 
 **Defect 1 confirmed**.
  * Fault in `CompileLazyFunction` / `Parser` reading source units 
 **Defect 2 confirmed**.
  * Fault in a worker touching torn-down `JSRuntime` / loader state 
 **Defect 3 confirmed**.

*(Note: If Full Page Heap slows allocation enough to mask the 35% race after ~15
20 loads, the fastest code-level A/B discriminator
alongside finishing the bytecode-cache-disabled replication
is **keeping bytecode caching ON while moving `EncodeStencil` to run synchronously on the compile worker before handing the `Stencil` to the main thread for `InstantiateGlobalStencil`**. That leaves Defects 1, 2, compile-side 3, and XDR encode/decode active while isolating only the Defect 4 concurrency race.)*

---

### 3. Classic `mozjs` Embedding Concurrency Rules Being Violated / Missed

1. **`JSContext*` vs `JS::FrontendContext*` thread affinity:**
   * A `JSContext*` is strictly bound to its single owning OS thread (`JSRuntime` is single-threaded for all `JSContext` operations; you cannot pass the main-thread `JSContext*` to a worker or create secondary `JSContext`s on worker threads in the same runtime).
   * Off-thread `CompileGlobalScriptToStencil`, `EncodeStencil`, and `DecodeStencil` must use **`JS::FrontendContext*`** (`JS::NewFrontendContext()`), and each `FrontendContext` instance itself is **single-threaded** (one per worker/task, never shared across threads).
2. **`JS::OwningCompileOptions` ownership semantics:**
   * `JS::CompileOptions` (`ReadOnlyCompileOptions`) is a non-owning view of `filename_`, `introducerFilename_`, and `sourceMapURL_`.
   * Crossing threads requires `OwningCompileOptions::copy(cx_or_fc, opts)` so `OwningCompileOptions` owns `js_pod_malloc`'d copies that match `~OwningCompileOptions()`'s `js_free()` calls. Shallow-copying pointers into `OwningCompileOptions` breaks `js_malloc`/`js_free` pairing.
3. **Stencil lifecycle vs `ScriptSource` / `HelperThread` / `ExtensibleCompilationStencil`:**
   * `InstantiateGlobalStencil` **must** run on the `JSContext*` main thread inside an active Realm (`JSAutoRealm`), and transitions the script into runtime-owned state (`ScriptSourceObject`, `SharedImmutableScriptDataTable`, potential `SourceCompressionTask` on SpiderMonkey's internal helper threads).
   * `JS::EncodeStencil` must not race with `InstantiateGlobalStencil` (or `ExtensibleCompilationStencil` / delazification merging) on the same `Stencil`/`ScriptSource`.
4. **XDR encode/decode option & buffer contracts:**
   * `DecodeStencil` and `InstantiateGlobalStencil` require matching `CompileOptions` flags (`discardSource`, `sourceIsLazy`, `asmJSOption`, `isRunOnce`, `noScriptRval`, `selfHostingMode`), must check `JS::TranscodeResult` (corrupted/truncated cache entries or `Failure_BadBuildId` must be rejected cleanly), and `JS::TranscodeBuffer` (`js::SystemAllocPolicy`) must be freed by C++ (`mozjs`), not across FFI by Rust's allocator.
5. **Global initialization / `JS_ShutDown()` ordering:**
   * `FrontendContext` operations read SpiderMonkey's process-global tables (atoms, static strings, well-known symbols, mutexes) initialized by `JS_Init()` and destroyed in `JS_ShutDown()`. Every worker holding or using a `FrontendContext` must exit and destroy its `FrontendContext` **before** `JS_ShutDown()`.
6. **Strict `js_malloc`/`js_free` vs Rust allocator separation:**
   * Even when both sides happen to target Windows `HeapAlloc`, Rust (`Box`/`String`/`CString`) and `mozjs` (`OwningCompileOptions`, `SourceText`, `TranscodeBuffer`, `SourceHook`) must never free each other's pointers; switching either allocator via build flags turns any hidden mismatch into an instant `0xc0000374`.

---

### 4. Minimal Correct Fix Architecture (Assuming Defects 1
4 Are All Real)

1. **Eliminate cross-thread `CompileOptions` pointer borrowing (Defect 1):**
   * Pass plain owned Rust metadata (`filename: CString`, line/column/flags) by value into the compile worker closure.
   * On the worker thread, construct `JS::OwningCompileOptions` and populate it via `OwningCompileOptions::copy()` / `setFileAndLine()` **while the moved `CString` is alive on that worker**, so `OwningCompileOptions` holds its own `js_pod_malloc`'d filename buffer and `~OwningCompileOptions()` frees only what `mozjs` allocated.
2. **Enforce copied `ScriptSource` retention with `Borrowed` `SourceText` (Defect 2):**
   * Keep `SourceOwnership::Borrowed` (`ownsUnits_ = false`) in `transform_str_to_source_text`, keeping the owned Rust `String` alive until `CompileGlobalScriptToStencil` returns.
   * Explicitly verify/enforce that `CompileOptions` does **not** enable `sourceIsLazy` or `discardSource` without an embedder `SourceHook`, guaranteeing `ScriptSource::assignSource` copies the source bytes into `mozjs`-managed `ScriptSource` memory before the worker drops the Rust `String` (preserving safe delazification).
3. **Replace detached threads with a bounded, joined worker pool (Defect 3):**
   * Remove all detached `std::thread::spawn` calls. Use a bounded engine worker pool where each worker thread owns a thread-local `JS::FrontendContext*`.
   * Track in-flight tasks via cancellation/join handles on loader teardown, and **drain/join all pool workers and destroy all `FrontendContext`s before `JS_DestroyRuntime` / `JS_ShutDown()`**.
4. **Serialize XDR encoding before main-thread instantiation on the compile worker (Defect 4):**
   * Run compilation and XDR encoding **sequentially inside the same worker task** using the worker's own `FrontendContext*` (never a `JSContext*`):
     1. `stencil = JS::CompileGlobalScriptToStencil(fc, owningOpts, sourceText)`
     2. If bytecode caching applies: `JS::EncodeStencil(fc, stencil, transcodeBuffer)` immediately on the worker while `stencil` and `ScriptSource` are exclusively owned and untouched by `JSRuntime` or `SourceCompressionTask`.
     3. Copy `transcodeBuffer` into a Rust `Vec<u8>` (dropping `TranscodeBuffer` on the C++ side) and dispatch the plain `Vec<u8>` to an async cache-writer task that never touches `Stencil`, `FrontendContext`, or `JSContext`.
     4. Send `stencil` to the main thread, where `JS::InstantiateGlobalStencil(cx, instOpts, stencil)` runs inside `JSAutoRealm` with no concurrent readers or writers.Z