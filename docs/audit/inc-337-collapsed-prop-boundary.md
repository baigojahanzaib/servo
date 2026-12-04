# inc-337: collapsed block props at end-block boundaries

## Measured defect

```text
foo<br><br>{<p>]bar</p>
```

With either `defaultparagraphseparator` value, deletion and forward deletion produced `foo<br>bar`, unwrapping the paragraph. WPT expects `foo<br><p>bar</p>`.

## Mechanism hypothesis

With two consecutive breaks before the paragraph, the break immediately before the paragraph is a collapsed block prop. Selecting the boundary into the paragraph deletes that invisible block separation, but it must not merge or unwrap the paragraph because the preceding visible break still separates the content. The one-break control intentionally behaves differently: deleting the only visible break merges the paragraph contents into the host.

## Fix

When a boundary-only selection ends at the start of a direct child block of the editing host and that block is preceded by a collapsed block prop, remove the prop and skip end-block merging. Content-carrying selections and selections starting inside blocks keep the existing merge behavior.

## Validation

Exact release validation of the final implementation:

- delete: 7839→7841 passing assertions; exactly the two default-paragraph target assertions fixed; zero regressions
- forwarddelete: 7486→7488 passing assertions; exactly the two default-paragraph target assertions fixed; zero regressions
- insertText: unchanged at 3008 passing assertions; zero regressions

Targeted controls also remained passing: the one-break case still merges as `foo{}bar`, and ordinary paragraph-to-paragraph boundary merging is unchanged.
