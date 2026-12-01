# Increment 42 — SW interception: net-side consultation gap pinpointed (session B true scope)

Empirical harness run (swfetchtest.html, beacon-encoded): full SW lifecycle now correct —
`install-fired / activate-fired` both dispatch (post-#314), `reg.active` observed, page
subresource loads complete — but the fetch event NEVER fires. Root cause found in the net
stack, not the worker side.

## The plumbing state (measured, not assumed)

- Worker side (stage 1, devin/sw-fetch-intercept): `Response(mediator)` arm in
  serviceworkerglobalscope.rs now constructs a real FetchEvent (real Request object from
  mediator.load_url) and dispatches it — compile-verified. respondWith consumption still
  unwired (mediator always answers None → network fallback, correct default).
- Manager side: `handle_message_from_resource` (serviceworker_manager.rs:291) already
  routes CustomResponseMediator messages to the active worker by longest-prefix scope.
  Registration into the net thread EXISTS: the manager sends
  `CoreResourceMsg::NetworkMediator(chan, origin)` at spawn (serviceworker_manager.rs:1005)
  and resource_thread stores it in `sw_managers` (resource_thread.rs:757).
- **The gap: `sw_managers` is written but never read.** `fetch()` in
  components/net/fetch/methods.rs:220 has no consultation step — no interception ever
  occurs regardless of registration state. This is the entire missing net-side piece.

## Session B refined implementation plan

1. In the fetch path (before the network hit — must be inside the async fetch so the
   manager round-trip can be awaited): look up `sw_managers` by request origin; if a
   manager exists, construct a CustomResponseMediator with a fresh GenericCallback,
   send it, await the callback. Some(CustomResponse) → synthesize the fetch Response
   from it (headers/raw_status/body are all carried); None → proceed to network exactly
   as today.
   - Access path question: fetch contexts are created per-load; the resource_manager
     owns sw_managers — the consultation must either thread the map (or a snapshot
     sender) into FetchContext, or the fetch task must query the resource thread.
     Decision point: inspect how FetchContext is constructed in resource_thread.rs
     (~line 757 area) and prefer threading a clone of the sender map at context
     creation (cheap, avoids per-fetch IPC).
2. Then wire respondWith consumption worker-side: store the mediator response channel
   keyed by event; when the respondWith promise resolves to a Response, serialize
   status/headers/body into CustomResponse and fire the channel. Promise-resolution
   wiring uses the existing native-handler pattern (promisenativehandler.rs).
   First-cut limitation acceptable: in-memory bodies only.
3. Verification harness is ready: /tmp/restylebench/swfetchtest.html + swfetch.js
   (beacon-encoded FETCH-EVENT url/method). Expected discriminator:
   `FETCH-EVENT type=fetch url=...subres.txt` appearing in the beacon log.

## Sized honestly

Step 1 is a focused net-stack insert (~50-100 lines + context threading) — half-day
lane-scale. Step 2 is the async-trickier half (promise wiring + Response body
extraction) — the remaining session-B bulk. Both are now fully specified with exact
entry points; no remaining unknowns of architecture scale.
