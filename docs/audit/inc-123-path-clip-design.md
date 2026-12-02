# Audit increment 123 — path()/shape() clip implementation design

**Date**: 2026-12-03 (windows session). **Status**: design banked — implementation-ready.

## Key discovery: infrastructure is mostly done

1. `path()` parses into `SVGPathData` whose `PathCommand` is `GenericShapeCommand<CSSFloat, CSSFloat, SVGPathPosition, CSSFloat>` — the SAME enum serves `shape()`, so one implementation covers both.
2. **Absolutization helpers already exist in stylo** (vendor/stylo/style/values/specified/svg_path.rs:543+): `CommandEndPoint::to_abs`, `AxisEndPoint::to_abs`, `ControlPoint::to_abs` convert relative commands to absolute given the current state position.
3. The polygon rasterizer + image-mask upload path from #443 handles everything downstream — path flattening just needs to produce `Vec<LayoutPoint>` + fill-rule.

## Implementation plan (~150-200 lines in components/layout/display_list/clip.rs or a new helper module)

1. In the clip.rs `BasicShape::PathOrShape` arm: extract fill-rule and commands.
2. Walk commands tracking current position (CoordPair), applying to_abs:
   - Move: start new subpath — NOTE: multi-subpath paths need nonzero/evenodd winding across contours; the existing scanline rasterizer already handles arbitrary winding since it accumulates crossings — treat concatenated contours as one point stream with pen-up handling. SIMPLEST correct approach: flatten each contour separately and feed the rasterizer a combined edge list (rasterizer currently takes one polygon — needs generalization to multi-contour, ~30 lines change: accept Vec<Vec<LayoutPoint>>).
   - Line/HLine/VLine: emit endpoint.
   - CubicCurve/SmoothCubic: flatten cubic bezier — de Casteljau subdivision to tolerance ~0.1px, or uniform subdivision 16-32 segments (simpler, adequate for clip masks). Smooth variants: reflect last control point.
   - QuadCurve/SmoothQuad: same for quadratic.
   - Arc: endpoint-to-center parameterization conversion (SVG spec F.6.5) then flatten as ellipse sweep. ~60 lines, the only mathematically nontrivial piece. DEFERRABLE: arcs in clip paths are rare; initial implementation may skip-emit (straight-line to endpoint) with the deviation documented.
   - Close: close contour.
3. Coordinate space: path() coordinates are px in the reference box (per css-shapes the reference box is the clip reference — typically border-box; verify against how polygon's reference box is computed in the existing arm and match it).
4. Feed contours into the generalized rasterizer; emit image-mask clip exactly as polygon does.

## Test plan

- Minimal: triangle via path() must match polygon() output exactly.
- Curves: circle-ish bezier path vs circle() comparison.
- Multi-subpath: two disjoint triangles in one path — both must clip.
- evenodd/nonzero fill-rule coverage.

## Effort honest estimate

Core (Move/Line/Cubic/Quad/Close + multi-contour rasterizer): ~150 lines, half a session. Arc exactness: +60 lines. The heavy lifting (rasterizer, image upload, webrender path, verification harness) is proven infrastructure.
