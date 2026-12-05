# inc-395: FontFaceSet membership for CSS-connected fonts

## Baseline

Exact WPT validation exposed two related membership defects:

- `fontfaceset-clear-css-connected.html`: after `document.fonts.clear()`, `size` was `0` instead of the required `1`; `clear()` removed CSS-connected font faces even though the specification says to remove only non-CSS-connected entries.
- `fontfaceset-update-after-stylesheet-change.html`: after removing the stylesheet containing `@font-face`, `size` remained `1` instead of becoming `0`.
- `fontfaceset-has.html`: the same stale membership made `has()` keep returning true for a FontFace whose rule had been removed.

## Mechanism

`FontFaceSet.clear()` cleared every set entry, loaded-font entry, and failed-font entry despite the specification saying only non-CSS-connected entries should be removed.

Stylesheet removal notification only marked the affected `FontFace` as no longer CSS-connected. It left the object in the FontFaceSet entries and in the loaded/failed/loading bookkeeping lists, so the object remained visible through `size`, iteration, and `has()`.

A second, less obvious mechanism kept whole-stylesheet removal from reaching membership at all for font-face-only sheets. Layout correctly computed a removed-font difference, but the style traversal fast path returned `Default::default()` when no element needed style traversal. Because a stylesheet containing only `@font-face` invalidates no element style, that fast path discarded the `WebFontSetDifference` before script could remove the FontFaceSet entry. Adding any element-affecting rule to the same stylesheet masked the defect in controlled probes.

## Implementation

`clear()` now retains CSS-connected entries in the set and loaded/failed lists while removing non-CSS-connected entries. The loading list is cleared per the specified clear operation.

Removed `@font-face` rules now remove their corresponding FontFace objects from the FontFaceSet and all membership bookkeeping before disconnecting them from CSS. Loading-list removal participates in the existing loading-completion bookkeeping.

Layout's no-traversal fast path now propagates the already-computed web-font difference instead of dropping it. This is mechanism-level rather than a font-face-only special case: any web-font cascade change must reach script even when no element style traversal is needed.

## Validation

Fresh release-binary validation passed all four exact checks:

- `fontfaceset-clear-css-connected.html`: 1/1 passing;
- `fontfaceset-update-after-stylesheet-change.html`: 1/1 passing;
- `fontfaceset-has.html`: 1/1 passing;
- `fontfaceset-check-error-status.html`: 1/1 passing.

A controlled font-face-only stylesheet-removal probe now changes from `before=1` to `immediate=0,false`, `afterlayout=0,false`, and `afterraf=0,false`. Before the layout propagation fix it remained `1,true` even after forced layout and animation frames.

The three now-passing WPT expectation files are removed.

## Remaining scope

This does not fully implement font-loading events, worker-specific readiness behavior, font matching descriptors, or stylesheet mutation cases beyond removal of whole rules. Those remain separate FontFaceSet defects.
