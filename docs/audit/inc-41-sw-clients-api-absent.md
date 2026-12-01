# Audit increment 41 — SW→client messaging: full defect chain mapped

Date: 2026-12-01. Dug while verifying servo#310 (FetchEvent) end-to-end.

## The chain, layer by layer

Beacon-instrumented service workers (fetch-beacon harness — results encoded
in fetch URLs to a logging server, bypassing the very messaging path under
test) revealed THREE stacked defects:

1. **`self.clients` is undefined** — the entire ServiceWorkerGlobalScope
   webidl surface is commented out upstream: `clients`, `registration`,
   `skipWaiting`, `oninstall`/`onactivate`/`onfetch` handlers all absent.
   No `Clients.webidl` exists at all. This is the head-of-chain blocker:
   without client objects there is nothing to call postMessage on.
   `matchAll()` throws TypeError because `self.clients` itself is undefined.

2. **Message routing exact-match bug** (fixed in servo#311): even if
   client objects existed, `ForwardWorkerMessage` in serviceworker_manager.rs
   looked up registrations by exact client-page URL against a scope-keyed
   map — virtually every message would have been silently dropped. Fixed
   with longest-prefix scope matching; necessary but not sufficient alone.

3. **`onmessage` on the window-side `navigator.serviceWorker` container**:
   unverified — couldn't be reached past the first two defects. The
   ServiceWorkerContainer does have a `message` event target per the
   webidl, but the firing path is unverified.

## Implications for the SW arc (updates inc-40 scoping)

The session decomposition gains a prerequisite piece:
- **Session A** (FetchEvent interface) — DONE, merged in servo#310
- **Session A2** (new): ServiceWorkerGlobalScope surface — implement
  `clients` (needs Clients.webidl + cross-thread client enumeration
  plumbing into the manager/constellation), `registration`, `skipWaiting`.
  skipWaiting is the smallest piece and independently valuable (worker
  update flow); `clients` is the architecturally significant one —
  client enumeration requires the constellation to know which event loops
  are controlled/uncontrolled clients of a scope, tracking that doesn't
  exist yet.
- Session B/C as scoped in inc-40.

Harness note: the fetch-beacon pattern (results encoded in fetch URLs to
a logging server, server writes query strings to a file) is the reliable
way to observe worker internals when the messaging path itself is the
subject under test. Reusable for all future SW-arc verification.
Artifacts: /tmp/restylebench/swfe4.js style + dripserver.py /swlog endpoint.
