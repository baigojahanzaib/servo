# Audit increment 50 — app-shell capstone test + the addAll gap

## Test: verbatim production app-shell recipe (install-cache → navigate → serve from cache)

Worker: install event populates cache via `cache.addAll(["/shell.html"])`;
fetch handler serves `mode === 'navigate'` requests cache-first with network
fallback — the canonical offline-first pattern.

## Results

1. `cache.addAll is not a function` — **CONFIRMED GAP**: Cache implements only
   put/match/delete/keys. add/addAll don't exist in the WebIDL. Every real PWA
   install recipe uses addAll — this is now the top SW-compat gap.
2. Navigation interception chain fired (SHELL-HTML-EXECUTED proves navigation
   completed); cache-first serve couldn't be discriminated because the cache
   was empty (blocked on finding 1). Note: neither the hit nor miss beacon
   inside the navigation respondWith chain reached the log — possibly
   fire-and-forget beacon fetches racing worker idle-teardown after navigation
   commit, or a respondWith-promise-chain timing subtlety specific to
   navigations. Worth one instrumented look AFTER addAll lands (the hit path
   is the meaningful discriminator anyway).

## addAll implementation shape (for the next session)

- WebIDL: uncomment/add `Promise<undefined> add(RequestInfo request)` and
  `addAll(sequence<RequestInfo> requests)` in Cache.webidl.
- Spec: for each request, fetch it (service-workers-mode none — no recursive
  interception) then put the response; batch atomicity (all-or-nothing) per
  spec step. Non-2xx or opaque-response-in-some-cases rejects.
- The hard part in servo: invoking the fetch pipeline from rust with a promise
  result. The DOM `fetch()` is webidl-generated glue; internal callers use
  net_traits request builders + ipc directly. Look at how `RespondWith` chain
  consumption (serviceworkerglobalscope.rs handle_respond_with_value) drives
  script-side async work — the same promise-chaining pattern applies. Budget:
  half-day including verification.
- Trivial userland workaround meanwhile: `fetch(u).then(r => cache.put(u, r))`
  per URL — worth documenting since PWA-framework-generated workers can't be
  assumed to use it.
