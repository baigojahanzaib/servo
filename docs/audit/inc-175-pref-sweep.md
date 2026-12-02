# Increment 175 — pref-gate sweep: mathml + canvas-capture verdicts

Following the LCP pref-gate discovery (inc-174), swept the remaining default-off prefs not already enabled by feather's init list (engine.rs enables ~40). Two candidates with real-site value assessed for implementativeness:

## mathml_core_enabled — DO NOT ENABLE (no-op or spec lie)

The pref only controls whether MathML-namespace elements get the `MathMLElement` DOM class vs plain `Element` (create.rs:167). Layout has no MathML implementation — the only mathml code in layout is `mathml_italics` (an OpenType font feature). No mfrac/msqrt/msup/mrow layout exists. Enabling the pref changes only the DOM interface class, nothing user-visible; Wikipedia/scientific math content renders as inline fallback text either way. MathML layout is an architectural-sized feature, not a pref flip.

## dom_canvas_capture_enabled — DO NOT ENABLE (hollow implementation)

`HTMLCanvasElement.captureStream()` exists (htmlcanvaselement.rs:707) but is hollow: it creates a `MediaStream` with a video `MediaStreamTrack` and returns — **no canvas frames are ever wired into the track**. Consumers would get a stream that produces zero frames forever. Enabling is strictly worse than absence: sites feature-detect captureStream and go down a dead-end path instead of falling back. Real implementation needs the canvas→media-frame pipeline hooked into the track's frame source.

## Remaining unenabled prefs assessed as not-worth-it

- `viewport_meta_enabled` — desktop browser; mobile viewport adaptation is a design question, not a gap
- `js_mem_gc_incremental_enabled` — perf-relevant but GC-behavior risk; needs measurement, deferred
- `layout_css_ellipse_corners_enabled` — niche spec corner
- test-only prefs (`*_testing_*`, `dom_test*`) — correctly off

## Sweep conclusion

The LCP pref-gate was a one-off miss, not a pattern: feather's init list already enables the genuinely-implemented gated features. No further flips warranted from this sweep. The pref-gate audit is closed.
