# inc-336: deletion ending at the start of a block

## Measured defects

```text
<ol><li>foo</ol>[bar<ol><li>]baz</ol>
```

Deleting the selection removes `bar` but also strips the second list's wrappers, producing trailing bare `baz`. WPT expects the second list and item to remain intact because the selection ends before any of their contents.

## Mechanism hypothesis

Equivalent-point normalization places the end boundary at offset zero of the end block. Since no end-block contents are inside the selection, that block is not a merge source. The implementation nevertheless computes it as the end block and runs the block-merge path, moving or unwrapping its contents.

## Fix

The first implementation treated every offset-zero end block as having no end block. It fixed the direct-list target but caused hundreds of regressions: boundary-only caret and selection deletion depends on block merging. Requiring actual selected content reduced but did not eliminate regressions. The remaining evidence shows that selections starting inside a block still require normal merging into that start block; for example, list contents after the boundary must move into a start `<p>`. The final rule is therefore narrower: skip end-block merging only when content is deleted in the editing host itself before an untouched end block.

## Validation

Exact release validation at the final commit:

- delete: 7838→7839 passing assertions; exactly the direct-list target fixed; zero regressions
- forwarddelete: 7485→7486 passing assertions; exactly the direct-list target fixed; zero regressions
- insertText: unchanged at 3008 passing assertions; zero regressions

A start-block control (`<ol><li>foo</ol><p>[bar<ol><li>]baz</ol>`) also remained passing in both directions, confirming that normal merging is preserved when deletion starts inside a block.
