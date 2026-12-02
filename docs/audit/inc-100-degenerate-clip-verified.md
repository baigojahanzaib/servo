# inc-100 — zero-area clip-path fix verified end-to-end; ebay artifact closed

## What was verified

The degenerate zero-area polygon clip fix (#428 + #430 repair) on a fresh release binary:

1. **Minimal repro** (`cliptest.html`): two elements with `clip-path: polygon(0px 0px, 0px 0px)` (2-point) and the 3-point variant are now correctly **invisible**; the no-clip control is visible. Previously both degenerate texts rendered visibly.
2. **In the wild — ebay.com**: the skip-link accessibility artifact that rendered as stray visible text at the top of the page is **gone**. The page renders essentially flawlessly: full navigation, search, category rail, live-streaming hero with viewer-count badge, QR code. No regressions — the hero live video still streams (the inc-94 post-srcset-fix state is preserved).

## Chain of the arc

- inc-96: ebay artifact root-caused to zero-area polygon clip-path in the visually-hidden pattern
- inc-97 correction: polygon/path clipping entirely unimplemented in servo (clip.rs match to `None`)
- #428: fix — degenerate-bbox polygons emit a zero-size rect clip through existing machinery
- #430: repair — `ref` binding (E0507 in the original as-merged revision)
- inc-100: verified end-to-end, repro + wild

## Harness lesson (banked)

`cargo check --release` in shell-new does NOT reliably recheck servo path-dependency
crates — a 7-second "Finished" means cached artifacts were reused, not that the tree
typechecks. #428 as merged carried an E0507 that the check passed spuriously; the
full release build caught it. **The full release build is the only reliable compile
verification for engine edits** (or force-recheck with a touch + careful log reading).

## What remains open (unchanged)

General (non-degenerate) polygon/path clipping is still unimplemented — feature-scale
(mask-based clips in the webrender path), documented in inc-97. Modern editorial design
uses decorative polygon clipping increasingly; remains the top CSS-feature gap candidate.
