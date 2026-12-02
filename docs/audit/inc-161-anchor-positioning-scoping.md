# Audit increment 161 — anchor-positioning scoping: half-synced stylo feature, architectural

## Finding

inc-155 confirmed `anchor-name`/`position-anchor` don't parse. Digging why:
vendored stylo **does** contain the properties (longhands.toml: anchor-name,
anchor-scope, position-anchor, position-area) but gated behind
`servo_pref = "layout.css.anchor-positioning.enabled"` — **a pref that does
not exist in servo's config** (components/config/prefs.rs has no anchor
entry). The vendored stylo is ahead of servo's pref plumbing — a half-synced
feature. Even if the pref existed: `components/layout/` has **no anchor
positioning machinery at all** (the `flip_anchor` symbols in positioned.rs
are unrelated bidi logic). Parsing is the cheap 5%; the actual feature is:

1. Anchor resolution — tree-scoped name lookup across the box tree with
   visibility/ordering rules (the spec's anchor resolution algorithm)
2. The positioning algorithm itself — absolute-positioning against resolved
   anchor rectangles instead of the containing block, with `position-area`
   grid integration
3. `position-try` fallback machinery — try-ordering, `@position-try` rules,
   overflow-triggered fallback evaluation requiring layout re-entry
4. Scroll/layout invalidation — anchored elements re-resolve when anchors move

That is a multi-week layout-engine feature — **architectural, not
lane-scale**. Correcting my earlier assessment that this might be
medium-tier: the stylo parsing presence is misleading; the engine work is
effectively from-scratch.

## Recommendation

Defer as documented-architectural. Impact mitigation already exists: kits
using anchor positioning fall back to JS positioning (floating-ui's raison
d'être), which works in servo — the absence costs performance/elegance, not
functionality. Re-evaluate if a site class shows breakage rather than
fallback.
