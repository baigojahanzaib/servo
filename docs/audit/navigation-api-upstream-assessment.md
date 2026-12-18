# Navigation API — upstream #50445 assessment (2026-12-18)

Read-only assessment of upstream servo/servo#50445 ("script: Initial
Navigation API implementation", draft, arihant2math, +3,880/−201 in 305 files,
opened Dec 2, last activity Dec 9, try runs failing). Companion to
`navigation-api-implementation-map.md`.

## VERDICT: (c) — feasible only as a post-deadline multi-week item

The draft does NOT solve the daily-driver defect that motivated the work, and
the missing part is the deepest one. Details below.

## 1. What it implements vs the minimal-viable slice

Implemented (real substance, not stubs — ~2,300 lines of non-WPT code):
- Full IDL surface (7 interfaces) + codegen registration + pref
- The navigate-event core: `fire_push_replace_reload_navigate_event`,
  intercept/commit handler steps, ongoing-navigation lifecycle, abort/reject/
  resolve finished-promise machinery
- pushState/replaceState modernization (history_handling behavior threading)
- `navigate()`, `reload()`, `entries()`, `currentEntry`, `updateCurrentEntry`,
  `canGoBack`/`canGoForward`, state serialization
- Same-document entry tracking (`update_entries_for_same_document_navigation`)

Missing or wrong for the actual defect:
- **back()/forward()/traverseTo() entirely absent** — the traversal methods.
- **The entries model is per-window and dies cross-document** — decisive.
  `Navigation.entry_list` is a `Vec<Dom<NavigationHistoryEntry>>` owned by the
  window; `initialize_entries_for_new_document` seeds exactly ONE entry (the
  current URL, index 0) in each new document. After any cross-document
  navigation `canGoBack` is therefore FALSE and entries() is length-1 —
  *precisely the broken behavior reddit's router hits today*. Shipping this
  as-is would be worse than nothing: routers that currently fall back to the
  History API would feature-detect `window.navigation`, switch to it, and lose
  back/forward completely.
- No constellation integration whatsoever (zero constellation files touched)
  — entries are never reconciled with the joint session history.

## 2. Cherry-pickability

Technically cherry-pickable in shape: 100% script/script_bindings/config —
no constellation coupling, no build-system surgery. But:
- Double divergence: the diff targets upstream-servo Dec-2 tip; our
  feather-engine has diverged from upstream AND carries heavy lane machinery
  in the exact integration files (document.rs, history.rs, window.rs,
  codegen). Bounded but real conflict mass; codegen regeneration required.
- The 273-file WPT-expectations mass does not transfer to our harness
  accounting and would need regeneration anyway.
- Estimate to cherry-pick + build + oracle-green: **1-2 days** — but see the
  verdict: what you then hold doesn't fix the defect.

## 3. What remains for the minimal viable slice after cherry-pick

The map's slice-1 items, re-costed honestly post-assessment:
- Entries-model rework — the deep item the draft lacks entirely: entries must
  be reconciled with the joint session history across cross-document
  navigations. Options: (a) constellation owns an entry-centric log and
  hydrates each new document's Navigation object through navigation params
  (plumbing: constellation→script serialization, ~3-4 days); (b) re-model
  joint session history entry-centrically end-to-end (riskier, longer).
  Neither exists anywhere in the draft.
- back/forward/traverseTo as promise-returning adapters over existing
  traversal plumbing: ~1 day once entries exist.
- Regression-safety validation of the feature-detection matrix (routers must
  not lose working fallback behavior): ~1 day of real-site verification.
- Cherry-pick base cost: 1-2 days.

**Total realistic minimum: 6-8 focused days** — double the pre-assessment
estimate, because the draft contributes the easy half (IDL/event-core) while
the hard half (entries correctness across documents) is untouched.

## 4. Verdict and rationale

**(c) — post-deadline multi-week item.** The Dec-21 deadline (3 days) cannot
fit 6-8 days of deep machinery even setting aside regression-safety. Shipping
the draft as-is is actively harmful (feature-detection regression worse than
absence — verified by reading the implementation, not speculation). Park with
this handoff; if the campaign resumes post-deadline, the sequence is:
cherry-pick the skeleton (1-2d) → entries-model rework (3-4d) → traversal
adapters (1d) → regression matrix (1d) → pref flip. The upstream draft's
navigate-event core is genuine head-start value for that future allocation —
the assessment that produced this document cost hours, not the weeks a blind
adopt-or-rebuild decision would have risked.
