# inc-267: table-cell line-break deletion

## Status

Investigation started after inc-266.

## Measured defects

Exact-release probes on the post-inc-266 build:

```text
<table><tr><td>foo<br></td><td>[]bar</td></tr></table>
  -> <table><tbody><tr><td>foo<br></td><td>bar</td></tr></tbody></table>

<table><tr><td>foo<br></td></tr><tr><td>[]bar</td></tr></table>
  -> <table><tbody><tr><td>foo<br></td></tr><tr><td>bar</td></tr></tbody></table>
```

WPT expects the trailing `<br>` in the preceding cell to be removed. The same probe without the `<br>` is unchanged, so the defect is specifically break cleanup across a table-cell boundary.

## Current hypothesis

Backward deletion reaches the preceding cell through the step-16 reverse descent. If the trailing break is classified invisible/extraneous it is removed as cleanup; otherwise the walk descends to the start of the `<br>` and deletion selection does not include the break itself. Thus the key measurement is whether the table trailing break is extraneous in the live editing layout. In noneditable layout a probe shows `<td>foo<br></td><td>bar</td>` height unchanged when hiding the break (21 -> 21), so it should be extraneous. The live editing measurement is affected by stale caret-placeholder layout in tables. Instrumentation showed the table break measuring 39 -> 21 (therefore non-extraneous) during deletion. After forcing editable layout construction, a browser-visible probe showed `<li>foo<br>` correctly changing 37 -> 19 when contenteditable was disabled, but `<td>foo<br></td><td>bar</td>` remained 39 -> 39 before hiding the break and only fell to 21 after hiding it. Thus the inc-266 contenteditable invalidation works for the list case but does not fully reconstruct or relayout editable caret-placeholder state inside table cells. This is a real incremental-layout invalidation defect, not evidence that the correct noneditable table layout treats the break as visible.

## Caution

The inc264 baseline logs used for regression comparison may include results from the temporary global whitespace-canonicalization experiment. No-`<br>` whitespace differences in that comparison are not necessarily regressions from inc-266.
