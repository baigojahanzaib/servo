# inc-503: Next big-ticket arc — candidate decomposition audit

**Status:** measurement/decomposition audit. Not an implementation entry document.
**Author:** Linux lane, 2026-12-10.
**Calibration arcs:** css-shapes shape-outside (inventory to completion in one lane-day, ~250 files across geometric contours, shape-margin, image contours); css-gaps (~one lane-day plus tail, ~980 implementable files, parsing + grid/flex painting + animation).

## Method

For each candidate from the gap analysis (raw-failure order): counted test files and ini expectation files in the local WPT tree, split testharness vs reftest composition, assessed harness-artifact mass, and — decisive — verified whether the feature's implementation already exists in the engine, since that determines whether failures are incremental gaps (cheap conversions) or greenfield engine work. Subtest counts are the gap analysis figures.

## Candidates

### editing — 15,313 failing subtests, 369 test files

- ~41 subtests/file: the count overstates the surface — these are heavily-subtested API-contract files, not distinct behaviors.
- 251/369 files exercise `execCommand`; testharness 200, reftests ~1. **This is an interaction/API suite, not a rendering suite.**
- `execCommand` infrastructure *exists* (`components/script/dom/document/editing.rs`), so failures are quality gaps in an implementation — but the gap mass is selection/IME/input-event synthesis, which is harness-adjacent in WPT: the tests drive selections and input events through machinery servo barely has. Estimated real implementable rendering-relevant fraction: low — most conversions would be editing-behavior correctness invisible on rendered pages without a caret/selection surface.
- User-facing rendering impact: **low** (editing chrome, not page rendering).
- **Verdict: harness-adjacent mass dominates; poor arc shape.**

### html — 12,657 failing subtests, 10,477 test files

- Not one feature — a grab-bag: canvas (3,359), semantics/element-behavior (3,078), browsers/navigation (1,068 — largely multi-process/navigation infrastructure), rendering (552), editing (531), syntax (403).
- Each subdirectory is its own arc with its own engine question (2D canvas completeness, iframe/navigation semantics, element-specific behaviors). `rendering/` is the only contiguous rendering sub-surface and it's small.
- **Verdict: not an arc — a mine. Extract sub-arcs (e.g. canvas) individually if desired.**

### svg — 8,640 failing subtests at only 39% passing, 1,052 test files

- Composition: 611 testharness (dominated by `types/` IDL/SVG-DOM API surface) vs 359 reftests (rendering).
- **Correction to the naive read:** servo is not SVG-absent — inline `<svg>` is laid out as a *replaced element* rasterized wholesale through resvg (`components/layout/replaced.rs`, `SVGElement`). The 39% passing reflects that pipeline. What fails: everything requiring SVG-as-DOM — partial rendering, text-in-svg integration, fragment/resource resolution across the document, animation, interactivity — plus rasterization fidelity gaps in the resvg integration itself.
- Real implementable subtests: the rasterization-fidelity class is genuine but bounded; the SVG-as-DOM class is the correct spec model and is **engine-scale** (a second layout engine inside layout). Existing audit docs (`svg-rasterization-job-lifetime-acceptance.md` et al.) show the rasterization integration has already been mined for its cheap correctness work.
- **Verdict: biggest headroom ratio is misleading — the headroom is mostly engine-scale SVG-as-DOM plus DOM-API surface, not incremental rendering conversions.**

### css-grid — 4,808 failing subtests, 2,672 test files, 1,438 ini files

- **The implementation exists and is in production use** — Taffy-backed grid with phase-1 subgrid already present (`components/layout/taffy/`). Failures are incremental feature gaps in a working implementation: ini mass concentrates in alignment (216 ini), subgrid (80), grid-items, grid-model, grid-definition, abspos, layout-algorithm.
- Harness artifacts: low — grid tests are static layout reftests/testharness with no input synthesis. Deferred-class mass (fragmentation, writing-mode) exists but is minority and honestly classifiable up front.
- User-facing rendering impact: **highest of the set** — grid is a top-three layout feature of the modern web; every conversion is visible page geometry on real sites.
- Arc size estimate (calibration): css-gaps converted ~90 files of one feature family in a lane-day. Grid's failing mass is larger but the per-file cost is lower — no parsing foundation needed (properties exist), no greenfield painting, incremental layout-algorithm gaps in an engine the lane already knows. Estimate: a multi-increment arc of shape-outside-plus-css-gaps scale, ~2–4 lane-days for the implementable majority.
- **Verdict: implementable-per-effort highest in the field; contiguous; proven domain.**

### mathml — 3,238 failing subtests, 556 test files

- **No MathML layout exists in the engine at all** — `presentation-markup` (306) and `relations` (204) test a layout engine that doesn't exist: mfrac, msup/msub/msubsup, munder/mover, mtable, operator stretching, mathvariant styling.
- Greenfield but unusually well-bounded: MathML layout is self-contained (its own specification chapter, its own box types), interacts with the rest of layout only through inline-level placement, and the spec is stable. Closest calibration analog: shape-outside — a greenfield layout feature with a bounded contour of behavior.
- User-facing rendering impact: high within its niche (STEM content is unreadable without it — not degraded, *absent*), but the niche is narrow compared to grid.
- Arc size estimate: larger than shape-outside (more distinct layout primitives) — ~2–3 lane-days for presentation-markup core.
- **Verdict: strong second — greenfield-cost against grid's incremental-advantage.**

### scroll-animations — 1,747 failing subtests, 292 test files

- 233 testharness — the surface is substantially API/behavioral (ScrollTimeline/ViewTimeline objects, animation-trigger integration) rather than pure rendering.
- No implementation in stylo/servo today, but it *integrates with* the existing animation engine rather than standing alone — a known-unknowns domain the lane has already mapped during the css-gaps animation work.
- User-facing rendering impact: moderate — scroll-driven effects are common but almost always progressive enhancement.
- Arc size: small-medium, ~1 lane-day or less.
- **Verdict: clean small arc — a good palate cleanser, but not big-ticket.**

## Ranking

| Rank | Candidate | Real implementable mass | Rendering impact | Est. size | Shape |
|------|-----------|------------------------|------------------|-----------|-------|
| 1 | **css-grid** | high — incremental gaps in a working engine | highest — core page geometry | 2–4 lane-days | clean increments |
| 2 | mathml | high — but greenfield | high in niche, absent-not-degraded | 2–3 lane-days | bounded greenfield |
| 3 | scroll-animations | medium — API-heavy | moderate | ~1 lane-day | clean small |
| 4 | svg | low-incremental — headroom is engine-scale SVG-as-DOM | high but costly | engine-scale | misleading ratio |
| 5 | editing | low — harness-adjacent mass dominates | low | n/a | poor |
| 6 | html | unmeasurable as one unit — a mine, not an arc | varies | n/a | not an arc |

## Recommendation: **css-grid**

The decisive factors: the implementation exists and is in production use, so conversions start on day one with no greenfield phase; the failing mass decomposes into named, bounded feature increments (alignment, subgrid phases, abspos interactions, intrinsic sizing, layout-algorithm edge cases) that sequence exactly like the css-gaps increments did; harness-artifact mass is low; and every conversion is user-visible page geometry on real-world sites — the highest rendering impact per subtest in the field. Grid is also the lane's proven domain contiguous with the css-gaps work just completed (same Taffy integration, same painting pipeline), which the css-gaps calibration says compresses arc time materially.

Suggested entry decompositions if approved: triage pass over the 216 alignment inis and 80 subgrid inis to separate implementable gaps from the deferred fragmentation/writing-mode classes, then increments ordered by failure mass.
