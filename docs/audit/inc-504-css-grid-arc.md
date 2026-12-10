# inc-504: css-grid arc decomposition

**Status:** arc entry document. Measurement-grade decomposition of the 4,808 failing subtests / 1,438 ini files in `tests/wpt/tests/css/css-grid`, mapped against the actual Taffy integration before any implementation, per the inc-502 pattern.
**Author:** Linux lane, 2026-12-10.
**Calibration:** css-gaps (~980 implementable files, one lane-day plus tail); shape-outside (~250 files, one lane-day).

## 0. Architectural ground truth (verified against source, not assumed)

The integration is `components/layout/taffy/` over the **Taffy 0.16.1** crate (grid feature). The decisive structural facts:

1. **Taffy owns the grid algorithm proper** — track sizing, placement, intrinsic contributions. Servo feeds it pre-resolved inputs and consumes positions.
2. **Servo pre-processes track lists before Taffy sees them**: `taffy/mod.rs` line ~351 "Expand simple fixed-count repeats into a flat track list" — servo manually expands `repeat(N, …)` but **auto-fill/auto-fit resolution is not meaningfully implemented in the integration**; the intrinsic auto-repeat computed-value tests in `parsing/` (14 files) and the `grid-auto-repeat-*` family in `grid-definition` fail around exactly this seam.
3. **Baseline plumbing exists end-to-end but is lossy**: `layout.rs` threads `child.taffy_baselines` back into item fragments (lines 324–338, 630–635), with the telling comment "This throws away baselines, but that's okay because Taffy internally performs a full layout of the item when sizing items for baseline alignment. This is slow, but correct." The machinery exists; the failures are in the baseline *values* produced for specific box types (fieldset/flex/grid/orthogonal items) and in last-baseline/baseline-group details.
4. **Abspos-in-grid machinery partially exists**: `positioned.rs` resolves the grid area as the containing block (lines ~1070–1087). The `abspos` cluster failures are about the *static position* resolution per align/justify-self (`grid-abspos-staticpos-*`), a distinct sub-mechanism.
5. **Subgrid exists in phase-1 form**: `SubgridAdoption` adopts parent tracks as *plain lengths only* — definite, non-intrinsic parent tracks. Everything else (auto/fr/intrinsic parent tracks, baseline-in-subgrid, subgrid+orthogonal) is unimplemented machinery.
6. **Auto margins in grid items: no handling found** in the integration — alignment-via-auto-margins is missing machinery, not a bug in existing machinery.
7. Aspect ratio is plumbed (`preferred_aspect_ratio` in the sizing path) — failures are edge-case interactions, incremental.
8. **Deferred classes established arc-wide and unchanged**: writing-mode vertical (104 ini files grid-wide — engine has no vertical layout at all, verified in the shape-outside arc), fragmentation (no fragmentation implementation), grid-lanes/masonry (no such layout mode). These are honestly excluded from the implementable surface below.

## 1. Cluster decomposition

Ini-file counts; a file typically holds several subtests. Ordered by implementable mass.

### Cluster A — baseline alignment (~199 files grid-wide; ~28 core in alignment/ + spread across subgrid/, grid-items/, layout-algorithm/)

- `grid-align-baseline-*` (18), `grid-justify-baseline-*` (5), row/column-axis-baseline-synthesized (5+), baseline-fieldset/flex/grid/table variants, `baseline-alignment-affects-intrinsic-size` (6 in layout-algorithm).
- **Machinery status: present-but-shallow.** Taffy performs baseline alignment; servo's side threads baselines through. The conversion surface is the *production of correct baseline values* across box types: first vs last baseline, synthesized baselines for boxes without natural ones, baselines of orthogonal/fieldset/replaced items, baseline alignment groups spanning multiple tracks.
- Classification: **incremental gaps in existing machinery** — the largest single conversion mass in the arc, high user-facing value (baseline alignment is the visible correctness difference in real form/card layouts).
- Dependency: none. Best first implementation target — machinery exists, failures are enumerable sub-behaviors.

### Cluster B — auto-repeat track expansion (~25 files across parsing/ 14 + grid-definition/ ~11)

- `grid-template-*-intrinsic-auto-repeat-computed*` (parsing), `grid-auto-repeat-dynamic/max-size/aspect-ratio`, `resolved-values` tests.
- **Machinery status: missing at the integration seam.** Servo pre-expands fixed repeats; auto-fill/auto-fit requires layout-dependent expansion (repeat count depends on available size, which requires the track-sizing pass — a chicken-and-egg the spec resolves with a defined algorithm) plus correct *computed-value* resolution (stylo must produce expanded or partially-expanded computed values).
- Two separable pieces: (B1) computed-value resolution — stylo-side, parsing tests; (B2) layout-time auto-fill/fit track expansion — integration-side, definition/layout tests.
- Classification: **missing machinery, but bounded and well-specified.** High leverage: auto-fit/auto-fill is *the* idiomatic responsive-grid pattern on the modern web — arguably the highest user-facing-impact single cluster in the arc despite moderate file count.

### Cluster C — positioned-grid-item alignment (~61 files in alignment/ + 36 in abspos/) — CORRECTED by measurement

- **Measured correction (post-decomposition triage, 2026-12-10):** the entire `grid-column/row-axis-alignment-positioned-items-*` family (18 files probed exhaustively) fails **only on `.grid 3`/`.grid 4` — the vertical writing-mode variants**. Horizontal positioned alignment already passes: taffy computes `candidate.static_position`, the integration consumes it (layout.rs:679) and threads align/justify-self flags into the hoisted box correctly. The abspos/ cluster decomposes the same way: 16 vertWM files + 15 orthogonal-writing-mode files are deferred-class; `positioned-grid-items-should-not-take-up-space` failures are subtests 7-12 (implicit-track interactions, genuine but small).
- **Residual implementable mass: small** — the `safe`/`outer-cb` alignment-safety variants (3 files, whole-file horizontal FAILs) and margin-border-padding positioned variants. Cluster C is effectively a minor tail cluster, not a first-class arc piece.
- Classification: mostly deferred-class (vertical) or already-passing; small horizontal residue.
- Dependency: independent of A/B.

### Cluster D — subgrid phases 2+ (~80 files in subgrid/)

- `auto-track-sizing-*`, `contribution-size-flex-tracks`, baseline-in-subgrid, orthogonal subgrid, `parent`-fr/intrinsic tracks.
- **Machinery status: phase-1 exists (plain-length definite parent tracks); the rest is missing.** Note the odd ini shape `expected: [PASS, TIMEOUT]` on some files — the phase-1 implementation has correctness/performance edges producing flaky timeouts; worth a hygiene look during the work.
- Classification: **missing machinery, medium-large.** Real but secondary user-facing impact — subgrid adoption on the web is growing but far below auto-fit.
- Dependency: partially dependent on B (auto/intrinsic parent tracks interact with auto-repeat resolution) and A (baseline-in-subgrid). Sequence after both.

### Cluster E — auto margins and content distribution (~15 files)

- `grid-item-margin-auto-columns-rows-*` (layout-algorithm), `grid-content-alignment/distribution` (alignment), align/justify with margin-border-padding for in-flow items.
- **Machinery status: auto margins missing entirely; content distribution present-but-gapped** (`grid-content-alignment-second-pass` — the second-pass redistribution after baseline sizing is its own specified algorithm step).
- Classification: missing machinery (auto margins — bounded, one mechanism); incremental (content distribution).

### Cluster F — intrinsic sizing and minimum-size edges (~20 files)

- `grid-minimum-size-grid-items` (4), `grid-size-with-orthogonal-child`, aspect-ratio interactions, `flex-sizing-rows-*`, `grid-as-flex-item-should-not-shrink-to-fit` (8) — grid inside flex / flex inside grid sizing interactions.
- Classification: incremental gaps in existing sizing machinery, heterogeneous — the long tail. Convert opportunistically per-file.

### Cluster G — percentage padding/margin resolution (~10 files)

- `grid-items-percentage-paddings/margins-*` — horizontal variants implementable, vertical variants deferred.
- **Machinery status: present; percentage resolution against grid areas has spec-subtle timing** (percentages resolve against the track size *after* track sizing — the spec's cyclic dependency rules).

### Cluster H — grid-model miscellany (11 files)

- `::first-line` propagation into grid items (pseudo-element machinery, not grid), scrolled-painting (paint/scroll interaction), gutters-and-tracks.
- Classification: heterogeneous small-nuance; several are not really grid features at all. Tail work.

## 2. Honest exclusions (deferred classes, arc-wide)

- **Vertical writing-mode**: 104 ini files (including `grid-alignment-stretch-vertical-rl/lr` 32, percentage padding/margin vertical variants, `vertWM` abspos). The engine renders vertical content blank — blocked on an upstream-scale writing-mode arc.
- **Fragmentation**: grid fragmentation tests — blocked on the fragmentation engine feature.
- **grid-lanes/masonry**: layout mode does not exist.
- Estimated excluded: ~150–200 ini files of the 1,438. Implementable surface: **~1,200 ini files**, of which the named clusters above cover ~450 and the long tail (grid-items heterogeneous, placement, orthogonal-flows edges) the remainder.

## 3. PR sequence (dependency order, per cadence rule — sequence or batch, no stacking)

0. **CRATE-LIMIT DISCOVERY (measured post-decomposition):** taffy 0.16.1 itself lacks last-baseline alignment — `grid_item.rs` carries the verbatim TODO "Support last baseline and vertical text baselines" — and `align-items: last baseline` dominates the baseline corpus. Taffy is a crates.io dependency, not vendored. **Decision (coordinator-approved 2026-12-10): defer vendoring; implement servo-side clusters first, decide the fork's carry requirements once they land.** Cluster A therefore splits: first-baseline horizontal mass is servo-side implementable (baseline *value* production), last-baseline mass is crate-blocked.
1. **PR1 — Cluster B auto-repeat machinery** (promoted after the cluster-C correction). B1 stylo computed-value resolution then B2 layout-time expansion — same concern, batch in one PR. Fully servo-side: the integration pre-expands fixed repeats manually at taffy/mod.rs:351; the missing seam is servo's own code. The highest-impact single feature.
2. **PR2 — Cluster E auto margins + content-distribution second pass.** Bounded missing mechanisms, servo-side.
3. **PR3 — Cluster A first-baseline horizontal values.** Baseline production across box types; enumerate first-vs-last split per file at implementation time. Note the box-type dependencies inside the family: baseline-of-multicol and baseline-of-line-clamp are blocked on nonexistent features (deferred), fieldset/flex/grid/table baselines are implementable.
4. **PR4 — Cluster D subgrid phases 2+.** Servo-side (the adoption mechanism is servo's own); depends on B (intrinsic parent tracks) and benefits from A (baseline-in-subgrid). Largest single machinery piece — evaluate splitting when scoped.
5. **Tail PRs — C-residue (safe/outer-cb variants), F/G/H heterogeneous clusters**, opportunistic per-file conversions as they decode.

## 4. Calibration estimate

css-gaps converted ~90 files/lane-day once painting machinery existed. Grid's clusters A/C are cheaper per file (machinery present, enumerable sub-behaviors); B/D are machinery builds comparable to the css-gaps parsing foundation. Estimate: clusters A+C in the first lane-day, B in the second, D the largest single piece. Arc completion (horizontal implementable surface) in **3–5 lane-days** with the tail trailing — comparable to but larger than css-gaps, justified by grid being the highest-traffic layout feature of the modern web.

## 5. Validation method per PR

`./mach test-wpt --release tests/wpt/tests/css/css-grid/<cluster-dir>/` with before/after ini accounting; full-directory sweeps for regression; visual decode via servoshell screenshots for reftest geometry, per arc convention. Honest negatives banked in the handoff with dig entries.
