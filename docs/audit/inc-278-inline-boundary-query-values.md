# inc-278: inline-boundary query command values

## Measured defect

After backward deletion merges differently formatted blocks, the collapsed caret is represented at the parent element boundary between two inline elements. For example:

```html
<p><font color="blue">foo</font><font color="brown">bar</font></p>
```

The DOM range is `P` offset `1`. Servo computed the effective command value from that parent element, yielding default black/serif/legacy-size-3 values. WPT expects the preceding inline formatting context (`rgb(0, 0, 255)`, size `4`, or `monospace` in the measured cases). This affected `foreColor`, `fontSize`, and `fontName` after both `delete` and `forwarddelete`.

## Diagnosis

The `{}` marker in generated editing tests denotes the visual boundary position, not a required DOM container/offset representation. At a collapsed element-boundary caret, the editing value of interest is the inline formatting context immediately before the caret when such a context exists.

## Implementation

For standard inline value commands, `queryCommandValue` now resolves a collapsed element-boundary position to the preceding inline child before computing the effective command value. Selection representation and mutation behavior are unchanged; this only corrects query-position resolution.

Manual exact-commit probe: the range remains `P` offset `1`, but `queryCommandValue("foreColor")` is `rgb(0, 0, 255)`.

## Validation

Full exact-commit release-build matrix validation:

| Matrix | Before | After | Change |
| --- | ---: | ---: | --- |
| delete | 7746/7842 | 7764/7842 | 18 fixed, zero regressions |
| forwarddelete | 7404/7491 | 7422/7491 | 18 fixed, zero regressions |
| insertText | 3008/3009 | 3008/3009 | exactly unchanged |

No measured `queryCommandValue` failures remain in the delete or forwarddelete matrices after this patch. Thirty-six exact passing metadata expectations were removed.

The first matrix fixed all remaining boundary-sensitive `foreColor` and `fontName` assertions but exposed the same duplicated fallback logic in the `fontSize` command. The patch was extended so both the generic standard-inline-value path and `fontSize` share one boundary-position helper.
