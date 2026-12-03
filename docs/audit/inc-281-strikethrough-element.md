# inc-281: strikethrough restoration element

## Measured defect

When deletion merges paragraphs with different text decoration and legacy styling is enabled, Servo restores line-through formatting with `<strike>`. WPT expects the spec element `<s>` in eight delete/forwarddelete assertions.

## Browser/spec note

The implementation carried a historical comment claiming browsers generate `<strike>` despite the spec. A current headless Chrome probe instead produced a CSS `<span style="text-decoration-line: line-through">` even with `styleWithCSS` false, so that comment is not useful evidence for preserving `<strike>` in this restoration path. WPT and the editing specification both use `<s>`.

## Implementation under validation

Create `s` elements when forcing a strikethrough value.

Validation is in progress.


## Validation

Manual exact-commit release probes for both backward delete and forwarddelete produced:

```html
<p><u>foo</u><s>bar</s></p>
```

Full exact-commit release-build WPT matrix:

| Matrix | Before | After | Change |
| --- | ---: | ---: | --- |
| delete | 7776/7842 | 7780/7842 | 4 fixed, zero regressions |
| forwarddelete | 7429/7491 | 7433/7491 | 4 fixed, zero regressions |
| insertText | 3008/3009 | 3008/3009 | exactly unchanged |

Eight exact passing metadata expectations were removed.
