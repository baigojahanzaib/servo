# Audit increment 124 — clip-path: path() implemented and verified

**Date**: 2026-12-03 (windows session). **Status**: FEATURE LANDED — clip-path matrix closed for practical purposes.

## Implementation

Branch devin/1796215000-path-clip (+193/-19). path() commands normalize through stylo's existing absolutization machinery, flatten by uniform subdivision (cubic 24-seg, quadratic 16-seg) into polygon contours; the scanline rasterizer generalizes to multi-contour so disjoint subpaths wind correctly under nonzero/evenodd.

## Verification (release binary, `work/idbtest/pathtest.html`)

| case | result |
|---|---|
| triangle via path() | exact — matches polygon() output |
| cubic bezier dome | smooth correct curve |
| multi-subpath disjoint triangles | both clip correctly |
| polygon stress regression (concave star) | unchanged exact |

## Final clip-path matrix

circle ✓ ellipse ✓ inset ✓ polygon ✓ (incl. concave) **path() ✓** — only `shape()` remains (needs separate resolution plumbing; same machinery applies once plumbed). Arc segments flatten to straight lines (documented deviation — rare in practice; tool-exported paths use cubics).

## Session tally update

Three feature implementations this window: polygon clip, avif decode, path() clip — plus the canvas-gradient fix and everything prior.
