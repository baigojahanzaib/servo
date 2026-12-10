# Same-site process reuse — decomposition (2026-12-11, Windows lane)

Why this document exists: multiprocess mode was measured on Windows at **4.3x the
memory cost of single-process at 32 tabs** (858MB vs 201MB working set, simple
pages), not the +13-15% the few-tab benchmark suggested. The cause: servo spawns
one content process per *tab*, with no consolidation across tabs. If same-site
tabs shared content processes the way Chrome's site-instance model does, mp cost
drops to roughly neutral for typical browsing and the crash-isolation flip becomes
shippable. This decomposes the problem into the spawn-decision ownership, the
fixed-cost anatomy, what consolidation requires, and what breaks.

## 1. Where the spawning decision lives — engine, not shell

`components/constellation/constellation.rs`:

```
get_or_create_event_loop_for_new_pipeline(webview_id, parent, load_data, is_private)
  ├─ registered_domain_name = domain(load_data.url)  (None for sandboxed)
  ├─ get_event_loop_for_new_pipeline(...)
  │    ├─ SANDBOXED_ORIGIN flag set → no reuse, ever
  │    ├─ about:blank / about:srcdoc → share creator's event loop
  │    └─ otherwise: look up host in
  │         browsing_context_group(webview_id).event_loops  ← per-group map
  └─ miss → EventLoop::spawn() → in mp mode, a NEW OS PROCESS every time
```

A reuse mechanism already exists (`event_loops: HashMap<Host, Weak<EventLoop>>`)
but it is scoped **per BrowsingContextGroup**, and every independent WebView (tab)
has its own group — groups are shared only across opener-related contexts
(`constellation_webview.rs`: "Every WebView has a single BrowsingContextGroup, but
that group may be shared amongst [related ones]"). The design intent in the map's
own comment is spec-correctness, not memory: within a group, same-eTLD+1 contexts
can use `document.domain` to become same-origin and share DOM objects
synchronously, which requires a shared event loop.

Consequence: cross-tab consolidation **never happens**, measured confirmation
below — even tabs on the same registered domain each spawn a process. The shell
has no influence over any of this; the entire decision surface is constellation-internal.

## 2. Fixed-cost anatomy of a content process — measured

Windows, release build, mp forced on, near-empty local HTML page per tab,
per-process private bytes (commit charge) and working set:

| process | private | working set fresh | ws after 60s idle |
|---|---|---|---|
| primary (browser) | ~120MB | ~121MB | ~126MB |
| content process, trivial page | **~30-31MB** | ~60-67MB | ~53-54MB |

Five same-host tabs → five content processes, each 30-31MB private, primary flat.
Working set inflates private by ~25-35MB of *shared* pages (system dlls, shared
jit/gpu mappings — counted per-process in ws but committed once), so private
bytes are the honest per-process marginal cost: **~30MB fixed per process for a
page whose content cost is effectively zero**.

Composition inference: at near-empty-page weight there is no page content to
attribute, so the 30MB is fixed runtime — mozjs engine baseline (runtime heap,
atoms, JIT stubs, GC nursery — typically the dominant share for an embedded
SpiderMonkey), the script-thread + layout machinery, ipc plumbing, and Rust/CRT
baseline. Because it is fixed runtime cost, **reuse is the only meaningful
lever**; shrinking the 30MB itself is a separate, much harder program (mozjs
baseline tuning) with no quick win in sight.

Cost model: mp memory ≈ 120MB + 30MB × (number of content processes). With
per-tab spawning, processes = live tabs. With same-site consolidation,
processes = distinct sites — for typical browsing (many tabs clustered on few
sites) that is the difference between 32 processes and perhaps 5-8.

## 3. What Chrome-style consolidation requires

Chrome's model: a *site instance* groups same-site browsing contexts; renderer
processes are reused for the same site browser-wide (unrelated tabs included),
bounded by a process cap after which assignment becomes effectively arbitrary.
Mapping that onto servo's machinery:

**Core change (small surface)**: lift the host→event-loop registry from
per-BrowsingContextGroup to constellation-wide, keyed by `(Host, is_private)`:

```
// constellation-wide, replacing the lookup half of the per-group map:
site_event_loops: HashMap<(Host, bool /*is_private*/), Weak<EventLoop>>
```

The per-group map's *guarantee* (same-group same-domain must share a loop) is
semantically subsumed: consolidating more contexts into one loop never violates
the document.domain requirement — it only adds sharing, never removes it.

**Constraints that must carry over (already in the reuse logic):**
- sandboxed-origin flag → never reuse (security boundary)
- about:blank/srcdoc → creator's loop (origin inheritance)
- private vs public must key separately — private tabs must never share a
  process with non-private ones (storage/net are already split the same way)

**Lifecycle**: the existing `Weak<EventLoop>` pattern transfers directly — when
the last pipeline in an event loop closes, the loop dies, `upgrade()` fails on
the next lookup, and a fresh process spawns. No new refcounting machinery
needed. This is the pleasant surprise of the decomposition: the lifetime model
was designed for reuse, just scoped too narrowly.

## 4. What breaks / open risks (the implementation dig list)

1. **Per-event-loop webview assumptions — VERIFIED LOW-RISK.** The fear was that
   script-thread internals might assume all their pipelines belong to one WebView.
   They do not: `ScriptThread` carries `webview_states:
   RefCell<FxHashMap<WebViewId, Weak<WebViewState>>>` — per-webview state keyed in
   a map, stored as `Weak` and "pruned lazily so that there does not need to be
   any management when WebViews are closed" (`script/event_loop/script_thread.rs`).
   The thread is architected for multiple webviews with independent lifetimes —
   exactly what consolidation needs. Residual risk is smaller-scale: individual
   features that key state per-loop rather than per-pipeline/per-webview (timers
   are per-loop but pipeline-attributed; the user-content manager and
   player_context arrive per-loop in `InitialScriptState` and need a read-through
   for webview-correctness). Audit scope shrinks from "verify the threading model"
   to "read-through of a few named subsystems".
2. **Crash blast radius**: one crashing tab now kills unrelated same-site tabs.
   Chrome accepts exactly this trade; users read it as "the site crashed".
   Feather's per-pipeline crash recovery (hard_fail=false + reload-on-death)
   already handles per-process death attribution.
3. **Hang coupling**: one tab's busy script serially blocks same-site tabs
   sharing the loop. Already true within a group today; consolidation widens it
   to unrelated same-site tabs. Chrome accepts this. Worth a user-facing note,
   not a blocker.
4. **IP literals / non-registrable hosts**: `registered_domain_name()` behavior
   for IPs and odd hosts needs pinning down — same-host reuse for IPs is safe
   and desirable (the measurement harness itself is a case), but verify what the
   function returns before relying on it.
5. **Process cap policy**: Chrome caps total renderers and then assigns
   arbitrarily. Servo can ship without a cap initially — the registry makes the
   cap a small follow-up, not a prerequisite.
6. **Attribution telemetry**: per-tab memory attribution (the shell's hover
   tooltip) gets murkier when processes serve multiple tabs; pipeline-id-level
   accounting is unaffected.

## 5. Expected effect

Rough model at 32 tabs, typical browsing clustering (say 8 distinct sites):
private memory ≈ 120 + 8×30 = ~360MB vs per-tab spawning ~1080MB vs sp ~250MB.
Mp goes from 4.3x cost to ~1.4x — and heavy single-site users (the 20-tab
burst-forward case) consolidate to **one** content process, matching sp within
noise while keeping crash isolation. The mp-default decision becomes shippable
on the evidence that was measured, not hoped.

## Lane note

All machinery is engine-side (constellation). Shell involvement: none for the
core change; the shell only observes process counts. Implementation sized at:
registry move + key change + carry-over of existing exclusions — a genuinely
small patch now that the script threading model is verified multi-webview-aware
by design. Remaining pre-implementation work: the named-subsystem read-through
(user-content manager, player_context scoping) and the `registered_domain_name`
behavior pin-down for IP literals, both hours-scale.
