# Audit increment 40 — service worker fetch interception: execution-ready scoping

Date: 2026-12-01. Scoping dig for the next multi-session arc, per fleet
backlog item 7 continuation. Entry points verified against the live tree.

## What exists (verified present)

- Full registration lifecycle: install→activate works end-to-end
  (servo#276/#277, verified — registration attributes reflect
  activated state)
- `longest_prefix_match` (serviceworkerregistration.rs:219) — the scope
  matching primitive
- `serviceworker_manager.rs` (1009 lines): per-origin scope-to-registration
  map, worker running-state management, message forwarding into scopes
- `ExtendableEvent` (extendableevent.rs, 103 lines) — base event class
  exists, but no respondWith/waitUntil plumbing
- serviceworkerglobalscope.rs:583 fires a bare `atom!("fetch")` event
  with a code comment acknowledging this is not the real thing:
  `// TODO XXXcreativcoder This will eventually use a FetchEvent interface`

## What's missing (the implementation surface)

1. **No FetchEvent at all** — no FetchEvent.webidl, no implementation file,
   no codegen binding. Must be created: interface with request, clientId,
   resultingClientId, respondWith(promise), plus ExtendableEvent
   waitUntil. Medium-large script-side work but mechanical — the DOM event
   machinery is well understood in this tree (drag arc proved it).
2. **No interception decision point in the net stack** —
   components/net/fetch/methods.rs has zero service-worker awareness. The
   spec's "handle fetch" algorithm step (match request URL against active
   registrations via longest-prefix) must be inserted in the fetch
   pipeline before network dispatch. This is the architecturally delicate
   part: fetch runs in net tasks, registrations live in script — a
   cross-thread query or a net-side mirror of the scope map is needed.
3. **No request routing into the SW scope** — the matched fetch must be
   serialized into the FetchEvent dispatched on the SW thread, and the
   respondWith promise resolution must pipe back into the net response.
   Response synthesis path (SW returns a handcrafted Response) vs network
   fallback (SW calls fetch() inside) both needed for real sites.
4. **Client lifecycle coupling** — controlled-vs-uncontrolled clients:
   a page only becomes controlled after the SW activates AND the page
   registers/claims it. First-load fetches must NOT intercept (SW isn't
   active yet); subsequent ones must. Claiming semantics (clients.claim)
   extend this.

## Scale verdict

Multi-session, confirmed — but NOT research-grade: every piece is a
well-specified spec algorithm, and the tree's event/IPC machinery is
proven. Estimated decomposition:
- session A: FetchEvent interface + respondWith plumbing + extendable
  event lifetime (script-side only, testable with synthetic dispatch)
- session B: net-stack interception decision + scope matching
  (cross-thread registration mirroring is the one real design decision)
- session C: response piping + controlled-client semantics + real-site
  verification (offline-first fixture, then a real PWA)

## Recommended entry point

Session A entry: create `FetchEvent.webidl` (spec interface), implement
`fetchevent.rs` mirroring extendableevent.rs patterns, wire the dispatch
site at serviceworkerglobalscope.rs:583 to construct a real FetchEvent.
The harness exists: swtest.html activation flow already drives workers to
activated state — extend it to register a fetch handler and observe.
