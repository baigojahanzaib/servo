# Increment 405: mozjs threading-rules audit

This was a read-only audit of `components/script` for SpiderMonkey threading-rule violations: JS objects and JSAPI entry points must only be used on the runtime-owning thread unless the specific API is documented as thread-safe. No definitive off-thread read/write of a GC object was found. The audit did find one concrete cross-thread ownership-contract violation in promise dispatchable lifecycle handling that is especially relevant to webview teardown/recreation.

## Exonerated or low-risk paths

* Generated DOM classes use `JSCLASS_FOREGROUND_FINALIZE` (`components/script_bindings/codegen/codegen.py`, propagated by `components/script_bindings/init.rs`). Their Rust objects are therefore dropped by foreground finalizers on the owning runtime thread, not by SpiderMonkey background finalization threads. Worker globals have separate runtimes, but the same rule applies per-runtime.
* `HTMLMediaElement`'s `PlayerMemoryAssociation` stores a raw `JSObject*` solely for `JS::AddAssociatedMemory` / `JS::RemoveAssociatedMemory`. Those entry points are explicitly exercised from a background finalizer in SpiderMonkey's own `testMemoryAssociation_BackgroundFinalized` test, so this is not a threading violation. It is still a latent moving-GC correctness concern because the raw pointer is not updated if compacting GC moves the object, but Servo currently defaults `js_mem_gc_compacting_enabled` to false.
* `media_frame_renderer.rs` crosses backend/router/WebRender threads with frame handles, GL ids, channels, and shared memory only. It contains no JS object or JSAPI use.
* Canvas and WebGL copy typed-array/image bytes into `GenericSharedMemory` or command messages. No `JSObject`, `JSVal`, or `Heap` appears in the backend-facing canvas/webgl message types.
* Streams store many `Heap<JSVal>` / `Heap<*mut JSObject>` values, but those values remain in DOM objects and stream algorithms on their owning script/worker runtime. No stream type containing them has a `Send` implementation or backend-thread handoff.
* Worker `postMessage` transfer arrays are temporary `Vec<*mut JSObject>` arguments to structured-clone serialization on the owning runtime; serialized bytes, not object pointers, cross to the other runtime. `ThreadSafeJSContext` only exposes SpiderMonkey's documented thread-safe interrupt-request calls.

## Concrete finding: dispatchable ownership can be stranded during teardown

SpiderMonkey's `JS::DispatchToEventLoopCallback` is explicitly a cross-thread API: it may be called from any thread, and if it returns true the embedding accepts ownership and must eventually run the `JS::Dispatchable` on the owning JSContext thread. SpiderMonkey's shutdown code documents the stronger contract that all successfully dispatched tasks have been run before shutdown. Failed dispatches must be transferred back so SpiderMonkey can account for and destroy them.

Servo's callback in `components/script/runtime/script_runtime.rs` wraps the opaque dispatchable pointer in `Runnable` and sends a closure to the script event loop. `DispatchableRun` both runs the C++ dispatchable and deletes its wrapper. However:

1. If the channel send fails, the callback returns false but the wrapper is simply dropped with `Runnable`; there is no `Drop` implementation and no exposed `transferToRuntime` / failed-task path. The registered task is neither run nor returned to SpiderMonkey.
2. Even when send succeeds, the queued closure can later be dropped without execution when a script thread/event loop exits or queued messages are discarded. `Runnable` again has no drop hook, so the dispatchable is stranded rather than run or transferred.
3. `ScriptThread::prepare_for_shutdown_inner` cancels task managers and the event loop does not have a dedicated drain step for accepted SpiderMonkey dispatchables before `Runtime` destruction.

This is not evidence of an off-thread write to a JS object: moving the dispatchable across threads is intentional and required by the API. The defect is ownership/lifecycle completion. Because dispatchables can contain `PersistentRooted` promise state and SpiderMonkey tracks their registration during runtime shutdown, teardown/recreation can plausibly produce leaked registrations, shutdown hangs, or destruction-order misuse. That makes this the highest-value threading-adjacent lead for the intermittent webview-respawn corruption hunt, even though the most direct expected symptom is a leak/hang rather than random heap corruption.

## Negative result

No canvas, WebGL, streams, media-frame-renderer, or worker path was found that sends a raw GC object pointer across a thread boundary and then dereferences it there. No direct `jsapi::`/`mozjs::` use exists in non-script engine components beyond macro-support crates. The most promising next experiment is not broader object auditing; it is instrumenting dispatchable accept/run/drop counts across forced webview teardown and adding a failure/teardown path that returns unrun dispatchables to SpiderMonkey instead of dropping them.
