# Increment 424: accessibility damage lost by layout-only queries

## Finding

Layout queries are deliberately not accessibility updates while script is still running. That is
correct for event ordering, but it also means that a query which performs real layout can lose the
accessibility damage for layout-only changes. The loss is especially visible when update-the-rendering
first performs its internal non-accessibility layout flush: the following rendering reflow can reuse
that layout without rerunning layout, leaving no `AccessibilityDamage::Layout` for the accessibility
tree update.

The concrete reproduction is simultaneous snap-to-lines WebVTT captions. Measuring overlapping cue
geometry invokes synchronous layout while video intrinsic sizing is still propagating. The first
accessibility update then contains newly laid-out cue descendants while the clipping ancestor video
still has stale small bounds. The AccessKit consumer clipping filter applies an asymmetric
filtered-sibling heuristic: `OVERLAPFIRST` is excluded, while `OVERLAPSECOND` is kept alive by the
next in-bounds media control. When the video bounds later become correct, unchanged cue descendants
are not re-evaluated, so AT-SPI exposes a defunct/missing first caption and a live second caption.

Servo's internal accessibility tree and serialized AccessKit payloads both contained both cue labels;
the failure was therefore not cue-tree generation. It was a timing/damage attribution failure feeding
stale clipping bounds into the consumer filter.

## Implementation

When accessibility is active and a non-accessibility reflow performs real layout, layout now records
that accessibility layout damage may have been lost. The next accessibility-capable update injects
layout damage at the document root, allowing the existing accessibility-tree layout-damage propagation
to recalculate clipping ancestors and descendant bounds. The flag is cleared only after that
accessibility tree update runs.

## Validation

Linux validation with the Feather shell on Xvfb:

- `SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always cargo check -p servo --test accessibility --features bundled_freetype` passes.
- The Feather release build passes.
- Same-track simultaneous overlap captions now expose both live static-text objects in AT-SPI:
  `OVERLAPFIRST` at box `196,416,271,42` and `OVERLAPSECOND` at box `169,374,324,42`; neither is
  defunct. The application log has zero panics and zero GStreamer criticals.
- The instrumented AccessKit stream now includes the corrected clipping video bounds `8,8,648,368`
  in the same update that introduces the cue nodes, rather than introducing cues while the video is
  still clipped to the stale `8,8,648,158` bounds.
- Regression probes remain correct: the default caption exposes `CAPTIONVISIBLE` at
  `182,416,299,42`, and separate-track automatic-line captions expose both `FIRSTCAPTION` and
  `SECONDCAPTION` at their expected non-overlapping positions. Both regression logs have zero panics
  and zero GStreamer criticals.

## Remaining limitations

- This repair intentionally uses document-root layout damage when damage was lost, so recovery is
  broader than a minimal subtree invalidation. It only occurs when accessibility is active and real
  layout ran in a non-accessibility reflow.
- The AccessKit consumer still does not generally re-evaluate unchanged descendants when a clipping
  ancestor's bounds change independently. Servo now avoids the stale-bounds input for this class of
  layout-query damage; consumer-side filter invalidation remains a possible separate hardening item.
