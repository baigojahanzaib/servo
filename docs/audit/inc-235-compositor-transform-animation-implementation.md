# Increment 235: compositor transform animation implementation (in progress)

Status: implementation complete enough for measurement PR; compile validation passes and initial release-build validation is positive. Not yet merged.

## Implemented direction

Narrow milestone from inc-234: keep script-side animation sampling, but avoid per-tick style/layout/display-list rebuilds for a narrow transform-only animation by updating a WebRender dynamic transform property.

Current branch edits implement the following plumbing:

1. New preference `layout_compositor_transform_animations_enabled`, default false.
2. Stylo helpers classify an `ElementAnimationSet` as exactly one non-script, ticking, transform-longhand-only animation with no ticking transitions or script inputs.
3. Layout collects eligible primary-element nodes while building the stacking-context tree. Stylo tracks whether keyframe composition was non-replace; add/accumulate animations are ineligible because their computed keyframes cannot necessarily be replayed correctly as isolated interpolated transform values.
4. `BoxFragment` transform reference frames can emit `PropertyBinding::Binding` instead of a static value when all conservative constraints pass:
   - primary element, not pseudo-element;
   - no independent `translate`/`rotate`/`scale` properties;
   - no perspective;
   - flat transform style;
   - zero-depth transform origin.
5. Binding keys are pipeline-namespace-derived with uid allocation starting at `0x8000_0000` to avoid the caret key derived from pipeline id.
6. `TransformAnimationBinding` metadata travels in `PaintDisplayListInfo` and `ReflowResult`: opaque node, binding key, border size, resolved 2D transform origin.
7. Script stores the latest binding table after each display-list-producing reflow.
8. On animation ticks, script samples the existing stylo animation value map. If conversion succeeds, it sends `PaintMessage::UpdateTransformAnimation` rather than dirtying style.
9. Paint stores the latest script-sampled transform per pipeline and merges it into the single dynamic-properties transaction along with pinch zoom and caret state.

## Important conversion constraint

Script conversion uses `Transform::to_transform_3d_matrix` with a reference box whose size is the fragment border-box size captured when layout emitted the binding. This supports size-independent operations and length-percentage resolution consistent with layout's transform conversion. If conversion still fails (for example an unsupported or non-finite matrix case), the tick falls back to the existing dirty/layout path rather than risking incorrect pixels.

## Validation results

Release-build Xvfb validation used `/home/ubuntu/wltest/validate_transformanim.py` against `/home/ubuntu/wltest/transformanim.html`.

| case | visual positions over 3/5/7/9s | rebuild evidence |
| --- | --- | --- |
| pref off | `(271,279) -> (429,279) -> (191,279) -> (351,279)` | `338` stacking-context-tree rebuilds in the 10s scriptprof window; layoutphase total 24ms |
| pref on | `(273,279) -> (431,279) -> (191,279) -> (351,279)` | no stacking-context rebuild line and no layoutphase line after initial layout |

Final exact-commit release validation: px and percentage translateX fixtures both moved `(271/429/191/351)` approximately as expected with no stacking-context rebuild or layoutphase lines. The `animation-composition: accumulate` control moved while producing 327 stacking-context rebuilds and normal layoutphase work, proving non-replace composition conservatively falls back. No panics. A finite 4s animation visually reset after finish; lifecycle fallback remains smoke-tested rather than deeply instrumented.

## Key ownership revision

Initial local validation used a uid counter that was unique only within one pipeline. Review before landing identified a real cross-pipeline collision risk because pipeline indexes within a namespace are disjoint but were not represented in the low uid bits. The allocator was revised to pack `pipeline_index << 8 | slot` into the high-uid range, preserving uniqueness across same-namespace pipelines for up to 256 binding slots per pipeline and practical pipeline-index ranges.

## Known unfinished/uncertain items

- Query-driven tree construction has no fresh animation input, so layout reuses the eligibility snapshot from the most recent reflow. A stale extra binding is harmless because its initial value is static and script only publishes updates for still-eligible animations.
- Lifecycle fallback is smoke-tested but not instrumented in detail: a finite non-filling animation visually reset after finish. The mechanism is expected to fall back because finished animations stop being sole ticking animations and `set.dirty` is set at finish.
- Multiple display-list rebuilds clear paint-side sampled values; initial display-list binding value should carry the correct static sampled transform from layout.
- Transform-origin z is conservatively rejected. Independent transform properties and preserve-3d/perspective are conservatively rejected. Non-invertible intermediate matrices are not pre-rejected because eligibility cannot cheaply prove they never occur; conversion failure still falls back per tick.
- Paint-side sampling state is keyed by binding uid within per-pipeline `PipelineAnimations`; binding keys are globally unique across same-namespace pipelines through pipeline-index-plus-slot encoding.
- Fragmented elements producing multiple transform `BoxFragment`s for the same node are not explicitly handled. This edge needs either deduplication or rejection before the feature leaves the narrow measurement stage.

## Validation plan

Use `/home/ubuntu/wltest/transformanim.html`:

```html
<div style="position:absolute;left:0;top:100px;width:100px;height:100px;background:#3f6fff;animation:slide 5s linear infinite"></div>
<style>@keyframes slide { from { transform: translateX(0px) } to { transform: translateX(400px) } }</style>
```

Enable `layout_compositor_transform_animations_enabled` in Feather prefs, run release build on Xvfb, and verify:

1. the blue box visibly moves;
2. script does not dirty/restyle the element every tick;
3. stacking-context/display-list rebuild counts do not increase at animation frame rate;
4. dynamic transform updates reach paint/WebRender;
5. finishing/canceling/changing the animation falls back to static layout behavior correctly.

Do not claim success unless both visible motion and avoided per-tick display-list rebuilds are measured. If dynamic properties move but script still dirties layout, document the milestone as a no-op.
