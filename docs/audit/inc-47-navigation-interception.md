# Audit increment 47 — navigation interception verified + the full SW capability matrix

## Verified this session (all live, harness-instrumented)

1. **Navigation/document loads ARE intercepted** — fetch events fire for document
   requests, not just subresources. With correct mode/destination transit (#333)
   the events carry spec-exact values: `mode=navigate dest=document` for
   navigations, `mode=cors dest=` for fetch() subresources, `mode=no-cors
   dest=image` for favicons. The offline-first app-shell pattern
   (`if (e.request.mode === 'navigate') respondWith(cachedShell)`) is viable.
2. **Passthrough works end-to-end** — `respondWith(fetch(e.request))` serves
   real network content through the worker with zero recursion (worker-originated
   fetches carry ServiceWorkersMode::None per script-side fetch() step 6).
3. **Promise-wrapped respondWith works** — `respondWith(new Promise(...))`
   resolving to a Response is awaited and consumed correctly.
4. **Byte-fidelity bodies** — binary content roundtrips exactly (inc-44).
5. **method+headers transit** — real POST methods and custom headers arrive
   worker-side (inc-46).

## The crash that was masking everything

The biggest single finding: `fetch(e.request)` PANICKED the worker thread
(null signal invariant — internal Request construction bypassed constructor/clone
initialization, inc-45). The crash was invisible end-to-end because the mediator
channel dropped with the dead worker and the net layer fell back to network —
"passthrough works" while everything worker-side was dead. Lesson for future SW
digging: always check the launch log for `thread: SW:` panics before trusting
behavioral evidence; network fallback is the perfect crash mask.

## Remaining gaps (priority order for the next session)

1. **POST body transit** — bodies are streaming IPC chunk constructs net-side;
   materializing means driving the chunk-request protocol to completion before
   dispatching the fetch event, then reconstructing the stream worker-side
   (`stream_from_body_init_bytes` machinery exists). Shape documented in inc-46.
   Multi-hour, contained. THE next item.
2. **clients API** — ServiceWorkerGlobalScope.clients absent (no Clients.webidl);
   needs cross-thread client enumeration plumbing. Scoping in inc-41.
3. **Update-registration flow** — re-registering a changed script defers forever
   (no controllee tracking; documented in serviceworker_manager.rs).
4. **waitUntil/lifetime semantics** — install/activate events don't gate on
   waitUntil promises; fetch events don't extend worker lifetime. Real PWAs
   depend on this for cache-population correctness.
5. **CacheStorage** — unverified end-to-end in SW context (probe-verified present
   in window context). Real offline PWAs need caches.open() inside workers.
