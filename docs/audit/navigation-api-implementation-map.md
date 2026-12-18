# Navigation API — costed implementation map (2026-12-18)

Scoping dig only — no implementation. Trigger: real-site defect — modern SPA
routers feature-detect `window.navigation`; reddit's polyfill-backed router
throws `InvalidStateError: Cannot go back` after any real cross-document
navigation, breaking in-app back/forward UX.

## 1. Spec surface (complete IDL inventory)

From `tests/wpt/tests/interfaces/html.idl`:

**Interfaces**: `Navigation` (the central object, EventTarget),
`NavigationHistoryEntry` (EventTarget; url/key/id/index/sameDocument/getState/ondispose),
`NavigationDestination` (same minus dispose), `NavigationTransition`
(navigationType/from/to/committed/finished promises), `NavigationActivation`
(from/entry/navigationType), `NavigateEvent` (12 attributes incl. canIntercept,
userInitiated, hashChange, signal, formData, downloadRequest, info,
sourceElement; methods intercept()/scroll()),
`NavigationCurrentEntryChangeEvent`, `NavigationPrecommitController`
(redirect/addHandler).

**Navigation methods**: `entries()`, `currentEntry`, `updateCurrentEntry()`,
`navigate()`, `reload()`, `traverseTo()`, `back()`, `forward()`, `canGoBack`,
`canGoForward`; events `navigate`, `navigatesuccess`, `navigateerror`,
`currententrychange`.

**Dictionaries/enums**: NavigationOptions/NavigateOptions/ReloadOptions/
UpdateCurrentEntryOptions/NavigationResult (committed+finished promises),
NavigationType (push/replace/reload/traverse), NavigationFocusReset,
NavigationScrollBehavior, NavigationInterceptOptions, NavigationHistoryBehavior.

**WPT oracle**: `tests/wpt/tests/navigation-api/` — 531 files in 13 suites
(navigate-event, navigation-methods, ordering-and-transition, per-entry-events,
precommit-handler, scroll-behavior, focus-reset, state, activation,
currententrychange, updateCurrentEntry-method, history-entry).

## 2. What already exists and is reusable

Strong foundation — much stronger than a cold start:

- **`JointSessionHistory`** (constellation/session_history.rs, 640 lines):
  past/future diff stacks with correct push/clear-future semantics, per-entry
  reload-vs-reuse (`NeedsToReload`), BFCache eviction budgeting, expiry.
- **Same-document diffs already modeled**: `SessionHistoryDiff::Pipeline`
  (history-state id + url changes, i.e. pushState/replaceState) and
  `SessionHistoryDiff::Hash` — traversal already applies them without reload
  (`NeedsToReload::No` path). This is exactly the machinery SPA same-document
  navigation needs.
- **Traversal plumbing end-to-end**: script `history.back/forward/go` →
  `ScriptToConstellationMessage::TraverseHistory` → per-webview traversal
  queue → `apply_session_history_traversal_request` applying diffs,
  completion notification back to embedder/webdriver. Cross-document and
  same-document traversal both already work for the History API.
- **`History.pushState/replaceState`** full implementation incl. state
  serialization (structured clone into history-state storage keyed by
  HistoryStateId) — `getState()` can reuse this storage verbatim.
- **Ongoing-navigation tracking** in window (`OngoingNavigation` cell) — the
  seed of the transition object lifecycle.

## 3. Gap list, dependency-ordered

1. **IDL + bindings skeleton** — all 7+ interfaces, window.navigation
   attribute, codegen registration. Mechanical. ~0.5 day.
2. **NavigationHistoryEntry model in constellation** — the joint session
   history currently stores *diffs*, not entries. entries()/index/key/id
   require an entry-centric view: synthesize entries from the diff stack or
   re-model. Key/id generation per spec (UUID-ish keys). ~1-2 days — this is
   the deepest structural gap.
3. **entries()/currentEntry/canGoBack/canGoForward** — read-only views over
   (2). Small once (2) exists. ~0.5 day.
4. **back()/forward()/traverseTo()** — thin adapters onto existing traverse
   plumbing returning NavigationResult promises (committed/finished resolve
   on traversal completion notification). ~1 day.
5. **NavigateEvent firing for push/replace/reload/traverse** — event object +
   dispatch ordering + `navigatesuccess/navigateerror` correlation with the
   ongoing navigation. ~2 days, depends on (2).
6. **`navigate()` method** — same-document interception path: creates entries
   without constellation round-trip when intercepted, else routes through
   normal navigation. ~2 days, depends on (5).
7. **intercept() + handler semantics** — the SPA interception contract:
   `canIntercept` rules, handler promise ordering, commit timing, scroll/
   focus reset. ~2-3 days, depends on (6). This is what actually lets routers
   take over navigation.
8. **updateCurrentEntry + state serialization** — small, reuses pushState
   storage. ~0.5 day, depends on (2).
9. **Deferrable**: `precommit-handler`/redirect (spec in flux, low usage),
   formData/downloadRequest on NavigateEvent, hasUAVisualTransition,
   scroll-behavior/focus-reset fine semantics, cross-origin edge cases,
   dispose events. Each ~0.5-1 day, none blocks SPA back/forward.

## 4. Minimal viable first slice — reddit-class back/forward UX

**Critical adoption caveat**: SPA routers feature-detect `window.navigation`
and switch strategies when present. A partial implementation can REGRESS
sites that currently work via the History-API fallback. The first slice must
therefore be correct for the traversal contract or stay hidden behind a pref.

Smallest correct slice (pref-gated `dom_navigation_enabled`):
- items 1+2+3+4 above — entries model, read-only accessors, back/forward/
  traverseTo wired to the existing traversal machinery with honest
  committed/finished promises.
- item 5 minimal: `navigate`/`navigatesuccess`/`navigateerror` fired for
  traversals and cross-document navigations with correct navigationType;
  `canIntercept=false` everywhere honest (no interception yet — routers fall
  back to listening+default behavior, which matches browser behavior for
  cross-document navs).
- NO `navigate()` interception, NO intercept() — deferred to slice 2.

Honest estimate: **4-6 focused days** including WPT oracle work against
navigation-methods + navigation-history-entry suites. Slice 2 (interception,
items 6+7) is a further 4-5 days and is what unlocks the full SPA takeover
pattern; it can land separately without regressing slice 1.

## 5. Upstream dedupe check — important

**Upstream servo has a draft PR: servo/servo#50445 "script: Initial
Navigation API implementation"** (issue #31869). State as of today:
- Draft, author arihant2math, opened Dec 2, last activity Dec 9 (9 days
  stale), try runs failing.
- 305 files, +3,880/−201 — most of that mass is WPT expectation updates.
- Implements: full IDL skeleton, the navigate-event core
  (fire_push_replace_reload_navigate_event, intercept/commit handler steps,
  entries initialization, updateCurrentEntry, Navigate, CanGoBack/Forward,
  entries management, state serialization).
- **Does NOT implement: back(), forward(), traverseTo()** — the traversal
  methods are absent, which is precisely the reddit-relevant surface. Unknown
  how entries are modeled vs the constellation diff stack (needs a read of
  the PR's navigation.rs before adopting anything).
- draft + failing + stale = not landable as-is, but the skeleton/navigate-event
  machinery is a large head start if its quality holds up.

**Recommendation**: do not duplicate — first action of any implementation
allocation should be a one-day assessment of #50445's navigation.rs (read
the actual diff, evaluate entries modeling against our diff-stack reality).
Either cherry-pick-and-fix or write fresh informed by it; decide then. The
cost estimates above are write-fresh; the adopt path could cut slice 1 to
2-4 days if the upstream entries model is compatible, or waste days if it
isn't — hence the assessment-first sequencing. Do not engage upstream
(no posting/PRs there per campaign rules) — this is read-only evaluation.
