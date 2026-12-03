# inc-287: deletion across empty blocks

## Measured defect

Collapsed backward and forward deletion stop at empty sibling blocks instead of skipping/removing them and merging the editable blocks beyond them.

Examples:

- `<div>foo</div><div></div><div>[]bar</div>` backward-delete should become `<div>foobar</div>`.
- `<div>foo[]</div><div></div><div>bar</div>` forward-delete should become `<div>foobar</div>`.
- Nested wrapper variants should likewise preserve the outer structure while merging content.

## Initial hypothesis

The deletion scans already remove editable invisible nodes, but empty blocks are visible/layout-significant and therefore terminate the scan. Deletion needs to distinguish truly contentful empty blocks used as placeholders from empty blocks separating two contentful blocks. This requires careful WPT validation because empty editable blocks can themselves be meaningful placeholders.

## Status

Investigation just started; do not implement without probing Chrome/WPT shapes for top-level and nested empty blocks.


Implementation experiment: treat a zero-child editable block container as cleanup-equivalent to an invisible node during deletion scans. This is narrower than redefining block visibility globally and does not affect non-editable empty islands or blocks containing placeholder `<br>` nodes. The change is initially layered on the inc-286 branch because the backward scan edit touches the same code; it will be rebased after #733 lands.


Chrome control probes refuted the first broad cleanup design: an empty block is preserved when deletion merely edits nearby inline text or when there is no editable block to merge with. Therefore empty blocks are not treated as invisible during initial caret positioning. Backward deletion records removed empty blocks and restores them if the scan reaches the root without a target or hits a table no-op boundary; forward deletion uses its existing invisible-node restoration mechanism. Empty blocks are only removal candidates in the block-boundary scans.


Manual validation exposed another boundary artifact: scans that walk out of the editing host can treat `html`/`document` as structural scan endpoints, so a parentless-root test is insufficient. Both directions now restore scan removals and stop when the scan leaves the original editing host. This also follows the inc-284 lesson that deletion scans must not treat harness/document structure outside the host as editable structure.


Backward host-boundary handling must not return before the indentation-element step: backspace at the start of an empty-edged blockquote/indented block still outdents even when there is no preceding editable content. The scan therefore restores empty blocks immediately but defers the no-target return until after the outdent branch.


The empty-block predicate also requires a zero-height border box. A childless block with padding, border, or minimum height is visible layout structure and must not be removed as collapsed cleanup.

## Manual validation

Exact release-binary probes now match the required shapes for simple and nested backward/forward merges. Control cases also behave correctly: trailing and leading empty blocks are preserved when no merge target exists, and a childless block with nonzero padding height is not treated as collapsed cleanup.


The first full matrix fixed all four empty-block assertions with zero delete regressions but regressed `foo{}<p>` forwarddelete. Diagnosis: an unconditional host-boundary return also suppressed the existing deletion of a current empty paragraph when no scan cleanup nodes had been removed. Host-boundary early return is now conditional on scan cleanup actually occurring; boundary scans with no cleanup fall through to the existing deletion path.

## Boundary refinement after the first matrix

The generated `{}` in `foo{}<p>` is a caret at the editing host boundary immediately before the paragraph. Chrome preserves a trailing empty block there, but the generated WPT expectation removes `<p>`. That pre-existing WPT behavior is handled by the ordinary current-block deletion path when the scan falls through. Therefore scan cleanup must only remove an empty block when it is between editable content on both sides. The refined mechanism checks for a preceding node (backward) or following node (forward) inside the editing host before recording/removing the empty block. Trailing and leading empty blocks are then left in place for the existing deletion path or restored as no-ops, preserving both the target merge cases and the `foo{}<p>` baseline behavior.

Manual release validation after the positional refinement:

```text
B_SIMPLE  <div>foobar</div>
F_SIMPLE  <div id="x">foobar</div>
B_NEST    <div><div><p>foobar</p></div></div>
F_NEST    <div><div><p id="x">foobar</p></div></div>
F_TRAILING <div id="x">foo</div><div></div>
B_LEADING  <div></div><div id="x">bar</div>
B_PADDED   unchanged nonempty padded block merge shape
P_HOST     foo
```

Thus the target empty blocks are skipped for merges, leading/trailing empty blocks are preserved at text-end positions, and host-boundary `foo{}<p>` once again deletes the paragraph as required by the generated WPT expectation.

## Full-matrix regression refinement

The first positional matrix fixed both backward and both forward empty-block assertions and kept forwarddelete/insertText clean, but regressed one backward leading-space non-editable-island assertion:

```text
 <span contenteditable="false">A</span><div>[]&nbsp;; ...</div>
expected trailing editable content to remain wrapped in <div>, got unwrapped host-level text
```

That regression was not caused by empty-block removal itself. Backward scans that reach the editing-host boundary historically no-op after the outdent step. The intermediate patch made that return conditional on empty blocks having been removed, allowing an unrelated pre-existing merge path to run when the scan had merely reached the boundary. The final mechanism restores the unconditional backward boundary no-op. Forwarddelete still needs its conditional fall-through so a host-boundary empty `<p>` can be handled as the direct block deletion target.

## Final validation

Exact release-build WPT matrix compared with the post-inc-286 baseline:

| Suite | Baseline | inc-287 | Fixed assertions | Regressions |
| --- | ---: | ---: | ---: | ---: |
| delete | 7802/7842 | 7804/7842 | 2 | 0 |
| forwarddelete | 7455/7491 | 7457/7491 | 2 | 0 |
| insertText | 3008/3009 | 3008/3009 | 0 | 0 |

Fixed assertions:

```text
delete:    <div>foo</div><div></div><div>[]bar</div>
delete:    nested wrapper form of the same empty-block boundary
forwarddelete: <div>foo[]</div><div></div><div>bar</div>
forwarddelete: nested wrapper form of the same empty-block boundary
```

The four corresponding stale WPT metadata expectations were removed. Manual controls also confirmed that trailing/leading empty blocks survive text-end deletion positions, a padded nonzero-height block is not treated as empty, and host-boundary `foo{}<p>` still removes the paragraph as generated WPT requires.
