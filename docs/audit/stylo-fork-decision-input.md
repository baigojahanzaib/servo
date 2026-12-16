# Stylo fork decision input

Analysis for the decision whether to fork `servo/stylo` and carry local feature
implementations, compiled from the inc-528 measurement and direct feature probes.
This document is input for a decision, not a decision.

## Why a fork is the only path

`stylo` is consumed as a pinned git dependency (`rev = "d363b07804a7a35a…"` in
`Cargo.toml`), not vendored in this tree — `vendor/stylo` carries only support crates.
Implementing any missing CSS feature means modifying stylo itself, which requires
either forking `servo/stylo` and repointing the dependency, or upstreaming. The
campaign operates downstream-only, so the fork is the only implementation path.
This is the decision: **fork stylo or permanently write off the largest remaining
WPT conversion mass**.

## Verified feature-gate mass (inc-528 data + direct probes)

All five probed features fail `CSS.supports` — they are missing at the parse layer,
so their failing subtests are pure feature-gate conversions, not exactness tails:

| feature | failing/total subtests | probe |
|---|---|---|
| calc-size() | 1,879 / 3,075 | `CSS.supports("width","calc-size(auto,size)")` = false |
| corner-shape | 984 / 1,125 | `CSS.supports("corner-shape","squircle")` = false |
| css-mixins (`--foo()` functions) | 620 / 733 | probe false |
| container queries | 675 / 1,093 | `container-type` unparsed |
| css if() | 246 / 256 | probe false |

**Sum: ~4,400 subtests of verified feature-gate mass**, plus secondary mass in
interpolation/animation variants of the same features. For comparison, the entire
editing whitespace-join arc — the most successful lane of the campaign — converted
~7,900 across four PRs and weeks. Nothing else on the board is within 4x of this.

Caveats, honestly stated:

- Container queries are the odd one out: the gating is layout-engine, not just
  parse — a full container-query implementation is the largest single piece here.
- css-animations (652 failing) is NOT counted above: those failures are largely
  timing/web-animations machinery exactness, not a stylo feature gate.
- Conversion of parse-gate mass is not automatic: parsing is the smallest part of
  most of these features. calc-size needs resolution + interpolation; corner-shape
  needs rendering; mixins need the substitution machinery.

## Cost shape per feature (ordered by mass-per-effort, estimated)

1. **calc-size()** — new calc primitive: parse + representation + resolution to
   lengths + interpolation support. Layout interaction is mostly confined to
   intrinsic sizing. Estimate: days. Mass: ~1,900. Best ratio on the board.
2. **css if()** — conditional substitution in the cascade. Parsing is easy;
   correct integration with the cascade order and registered custom properties
   is the depth. Estimate: days. Mass: ~250 direct + unknown downstream.
3. **css-mixins** — dashed-function definition and invocation machinery.
   Architecturally novel (new cascade-time substitution pass). Estimate: days-weeks.
   Mass: ~620.
4. **corner-shape** — border-corner rendering in webrender display-list paths.
   Parse is trivial; rendering is real work. Estimate: days-weeks. Mass: ~980.
5. **container queries** — layout-engine feature requiring query evaluation
   during layout with style invalidation. The biggest single piece. Estimate:
   weeks. Mass: ~675.

## Fork mechanics (the cheap part)

1. Fork `servo/stylo` into the campaign org, branch off the pinned rev.
2. Repoint the eight stylo git dependencies in `Cargo.toml` at the fork.
3. Implement features on feature branches of the fork; the servo repo consumes
   them by rev bump — one Cargo.toml commit per stylo landing.
4. Cost of the fork mechanism itself: hours. The cost is the feature work.

Risks: divergence from upstream stylo grows with every carried patch; syncs get
progressively harder (the feather-engine experience with servo itself applies).
Mitigation: implement in maximally upstream-shaped form, keep patches
self-contained, sync the pinned rev only deliberately.

## Recommendation shape

If the campaign wants the remaining conversion mass at all, the fork is the only
door and calc-size() is the right first feature (best mass-per-effort, bounded
blast radius, verifies the fork mechanics on a real deliverable). If the fork is
rejected, the conversion board is honestly exhausted: everything non-stylo left is
multi-day architectural (progressive stream parser, WebCodecs) or small exactness
tails, and the campaign's center of gravity should shift to stability, product
features, or measurement infrastructure.
