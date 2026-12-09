
## Addendum 3 — implementation-relevant structural detail (from implementation attempt)

The keyframe infrastructure is more elaborate than the selection logic suggests: `computed_steps` carry per-property precomputed links (`AnimationValueOrReference::NotDefinedHere(offsets)` with `preceding_declaration`/`following_declaration` indices), and endpoints 0%/100% are synthesized into the steps. Consequences for the fix:

- The extrapolation failure is NOT the global prev==next early-return (rare, since endpoints exist); it's the per-property sparsity path: a property present only in fractional keyframes (0.25/0.75) is absent from the synthesized 0%/100% endpoints, so sampling near 0/1 yields no bracketing pair for that property.
- `next_relevant_keyframe_for_property_in_direction` follows the precomputed links and can resolve across the gap — the fix must extend this scheme: when the nearest declaration link in the sampling direction doesn't exist, select the nearest pair in the opposite direction and extrapolate, rather than pinning to a single keyframe or skipping.
- The precomputed-link structure means the fix likely belongs in `generate_for_keyframes` (how links/sentinel values are computed for edge keyframes) or in the selection logic consuming them — implementer must read both before editing; the `panic!("Referenced keyframe does not set property")` invariant constrains what link targets are legal.
- Positive: discrete fallback (`progress < 0.5 → from, else to`) already exists in `calculate_value`, partially covering cause-3's mechanics once transition-behavior wiring exists.

Recommended as a fresh-context implementation item: spec-sensitive (web-animations §4.4.3 keyframe interpolation progress; css-easing tangent extrapolation), with the WPT interpolation files as direct oracle.
