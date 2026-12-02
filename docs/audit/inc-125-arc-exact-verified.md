# Audit increment 125 — path() arc exactness implemented and verified

**Date**: 2026-12-03 (windows session). **Status**: path() spec-complete for all segment types.

## What shipped

Branch devin/1796218000-arc-exact. Full SVG endpoint-to-center conversion (spec F.6.5) replacing the line-to-endpoint fallback: radius correction when radii too small, center parametrization with large-arc/sweep flag resolution, uniform angular subdivision (12 segments per pi radians, min 2).

## Verification (release binary)

- Half-circle dome arc (`A 100 100 0 0 1`): smooth exact curve, visually verified
- Full circle via two arcs: matches `circle()` reference rendering
- Pixel-probe caveat documented: browser chrome offsets capture coordinates — visual verification authoritative

## Final clip-path state

**Every basic-shape function spec-complete**: circle ✓ ellipse ✓ inset ✓ polygon ✓ path() ✓ (all segment types). Sole remainder: `shape()` — assessed and deferred: requires CSS position-resolution plumbing (keywords/percentages/relative endpoints, ~150+ lines) for a feature with near-zero adoption (Chrome 135+, May 2025). Infrastructure note: same rasterizer machinery applies once resolution is plumbed.

## Harness lesson banked

Zombie feather-ui.exe processes hold the shipprobe binary ("Device or resource busy" on copy) — kill ALL PIDs before staging.
