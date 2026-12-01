# Audit increment 51 — addAll implementation unlock found

## The key discovery

The DOM `fetch()` is a shared free function, directly callable from rust:

```rust
// components/script/dom/workers/workerglobalscope.rs:1135 (and window.rs:2407)
Fetch(self.upcast(), input, init, realm) -> RootedPromise
```

Signature: `Fetch(global: &GlobalScope, input: RequestOrUSVString,
init: &RequestInit, realm: &mut CurrentRealm) -> RootedPromise` — defined in
the fetch module (grep `fn Fetch(` in dom/fetch). Takes the SAME
RequestOrUSVString the Cache methods already use, so URL resolution against
the base is handled inside (DOM fetch resolves relative input per spec).

## Implementation shape (now concrete, est. 2-4h + verify)

1. Cache.webidl: add `add(RequestInfo)` / `addAll(sequence<RequestInfo>)`.
2. In cache.rs Add_All: for each input, call the free `Fetch()` — spec requires
   service-workers-mode none for these fetches (no recursive interception);
   check how Request constructor inside Fetch sets it — worker-originated
   fetches already get None per script fetch step 6, so this may be free.
3. Chain each fetch promise with the native-handler pattern already used for
   respondWith consumption (serviceworkerglobalscope.rs handle_respond_with_value):
   on resolve with a Response, run the existing Put storage-write path (factor
   it out of the webidl `Put` into a shared helper taking key+Response).
4. Atomicity: collect completions; reject the outer promise on first failure,
   resolve undefined when all complete. Spec note: already-completed puts are
   NOT rolled back in servo's simplified model — document deviation (spec
   wants all-or-nothing; even Firefox has historically been lax here).
5. Non-2xx responses: spec rejects — check status in the chain handler.
6. Verify: rerun the app-shell capstone verbatim (harness already in
   /tmp/restylebench: swappshell.js + appshelltest.html). Discriminator:
   `INSTALL-CACHE-POPULATED` then `NAV-SERVED-FROM-CACHE` on the navigation.

## Secondary open item carried from inc-50

Fire-and-forget beacon fetches inside the NAVIGATION respondWith chain didn't
reach the log in the capstone run (subresource-fetch beacons in the same
positions work fine). Either worker idle-teardown racing navigation commit or
a navigation-specific respondWith timing subtlety. One instrumented look after
addAll lands — the NAV-SERVED-FROM-CACHE beacon is the capstone discriminator.
