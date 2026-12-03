# inc-279: backward delete at indentation boundaries

## Measured defect

Backward delete at the start of a blockquote/indented block merges text onto the preceding line without preserving block separation. Example:

```html
foo<blockquote>[]bar</blockquote>
```

Servo produced `foobar`; WPT expects `foo<br>bar`.

## Diagnosis

The delete command has a spec step for this case: at the beginning of an indented block, block-extend the collapsed position, collect editable leaf nodes in the affected block range, outdent them, and return. Servo had only a `TODO` at step 10.

## Implementation under validation

Implement delete step 10 using the existing block-extension and outdent machinery.

Validation is in progress.


## Additional root cause found during validation

The first manual validation still produced the old output because Servo's `is_indentation_element` required every candidate to be a `div` with margin. The specification defines any `blockquote` as an indentation element; only `div` requires margin. Bare and styled blockquotes therefore never reached the outdent machinery. The patch includes that correction.

A second pre-existing defect was confirmed while validating this path: the outdent command's editable-descendant test used `traverse_preorder`, which includes the node itself, so no editable node could ever qualify as a leaf. Collapsed and non-collapsed manual outdent probes both left `foo<blockquote>bar</blockquote>` unchanged. The patch adds a real descendant test and shares it between delete step 10 and the outdent command.


## Validation

Manual exact-commit release probes:

- `foo<blockquote>bar</blockquote>` backward delete -> `foo<br>bar`
- `foo<blockquote><blockquote>bar</blockquote></blockquote>` -> `foo<blockquote>bar</blockquote>`
- `foo<blockquote style="color: blue">bar</blockquote>` -> `foo<div style="color: blue">bar</div>`
- `foo<blockquote><p>bar<p>baz</blockquote>` -> `foo<p>bar</p><blockquote><p>baz</p></blockquote>`
- direct `outdent` on `foo<blockquote>bar</blockquote>` now also produces `foo<br>bar`

Full exact-commit release-build WPT matrix:

| Matrix | Before | After | Change |
| --- | ---: | ---: | --- |
| delete | 7764/7842 | 7776/7842 | 12 fixed, zero regressions |
| forwarddelete | 7422/7491 | 7422/7491 | exactly unchanged |
| insertText | 3008/3009 | 3008/3009 | exactly unchanged |

All twelve fixed assertions are blockquote deletion cases; twelve exact passing metadata expectations were removed. The direct outdent change was manually validated because the standard matrix does not exercise the outdent command.
