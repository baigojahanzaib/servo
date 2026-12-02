# Increment 180 — spotify crash root-caused: SW install-path promise assertion on corrupted/invalid object

## gdb evidence (debug binary, open.spotify.com, ~2s into load)

```
Thread "SW:open.spotify" received signal SIGSEGV
#0 JS::IsPromiseObject(JS::Handle<JSObject*>)  [mozjs]
#1 mozjs::rust::wrappers2::IsPromiseObject
#2 Promise::new_with_js_promise(cx, obj) — dom/promise/promise.rs:227
#3 ServiceWorkerGlobalScope::dispatch_install — serviceworkerglobalscope.rs
#4 run_serviceworker_scope closure — thread main of the service worker
```

The crash fires in the service worker's install event handling, on the `waitUntil` promise-extraction path. It reproduces cross-platform (windows inc-176/servo#573, linux this dig), ~2/3 of runs within seconds — heavy-SW sites hit it during their earliest boot activity.

## The defective contract (serviceworkerglobalscope.rs:701-740 + promise.rs:222-240)

`dispatch_install` drains `event.take_extended_promises()` — the values page JS passed to `event.waitUntil(...)`. For every object-typed value it calls `Promise::new_with_js_promise(cx, obj)` which does `unsafe { assert!(IsPromiseObject(obj)) }`.

Two independent defects at this site:

1. **Spec violation + panic-by-design**: `waitUntil` accepts ANY value per spec — non-promise objects resolve immediately. The code checks only `val.is_object()`, so a service worker passing a thenable or any non-promise object hits a hard assert — in release (where the access violation was first seen) the assert may be compiled differently but the memory access is identical. `waitUntil({})` or `waitUntil(thenable)` crashes the browser process. Spotify's SW does something in this family during install.

2. **Memory-validity exposure**: the SIGSEGV inside a trivially-thin FFI getter (rather than a controlled assert-panic) indicates the object memory itself is invalid when read. The `Heap<JSVal>` storage in ExtendableEvent is traced in principle — but the raw `JSVal` round-trip (`heap.get()` → `val.to_object()` → new HandleObject) detaches the value from the heap wrapper: if a GC moves or collects between `take` and use, the raw object pointer dangles. The intermittent timing (crash depends on GC scheduling during the heavy install workload) is consistent with a moving/compacting collection or a rooting gap in this window.

Either defect alone kills the process on real SW-heavy sites; they compound at the same line.

## Fix shape (small, lane-scale)

- Immediate: replace the assert-and-crash path with the spec-correct discriminated handling — check `IsPromiseObject` as a boolean, not an assert: promises get the native-handler chain; non-promise objects/values resolve immediately per spec (the respondWith path at line 656 already implements exactly this discrimination pattern for fetch events — mirror it).
- The validity question needs a rooting audit of the take→use window regardless: even with discrimination, calling `IsPromiseObject` on a dangling object still crashes. The safe shape roots each object (`rooted!` already does) BEFORE any FFI touch — the current code roots and then calls, which is correct only if the value survived validly until the root; the audit question is whether the raw JSVal extraction itself is the dangling point.

This fix unblocks every SW-registering heavy app (spotify tier-0) and removes a whole-process crash class — highest-value lane-scale item currently open.

## Verification plan post-fix

open.spotify.com should survive install dispatch: either boot further or fail softly. Probe = repeated launch runs measuring survival at 10s (current repro kills ~2/3 within seconds).
