# inc-286: backward-delete non-editable islands

## Measured defect

Forward deletion already treats non-editable islands atomically, but backward deletion still descends into or stops before them. WPT expects the island itself to be the backward deletion target.

Examples:

- `foo<span contenteditable=false>bar</span>[]baz` should become `foobaz`.
- `<p>abc</p><ul contenteditable="false"><li>def</li></ul><p>[]ghi</p>` should merge as `<p>abcghi</p>` or `<p>abcghi<br></p>`.
- `<ul><li>abc</li><li contenteditable="false">def</li><li>[]ghi</li></ul>` should become `<ul><li>abcghi</li></ul>` optionally with a placeholder break.

## Experiment

Handle two cases separately:

1. A direct preceding inline non-editable island is removed atomically and deletion ends; no following or preceding editable character is deleted.
2. While scanning backward across a block boundary, remove a trailing non-editable island at the end edge of the preceding editable subtree, clean up editable ancestors that become empty, and re-run backward deletion at the unchanged caret when the caret is inside a nested block. This mirrors inc-284's continuation behavior while avoiding extra character deletion for inline islands.

Validation requires full delete/forwarddelete matrices.


A full-matrix experiment fixed eleven assertions but regressed a case where a non-editable span alone inside a preceding `div` must be preserved while the surrounding blocks merge. Deep trailing-island inspection is therefore restricted to list containers; ordinary editable `div` blocks are not treated as transparent wrappers for this deletion mode. Two nested-list cases remain open and are documented in the lane handoff.

## Exact validation

| matrix | before | after | result |
| --- | ---: | ---: | --- |
| delete | 7791/7842 | 7802/7842 | eleven compare-innerHTML assertions fixed, zero regressions |
| forwarddelete | 7455/7491 | 7455/7491 | unchanged |
| insertText | 3008/3009 | 3008/3009 | unchanged |

The fixed assertions are the seven direct inline/block island cases, three nested-list block cases, and one leading-space non-editable island case. Two nested-list merge-shape cases remain measured failures: one preserves an unwanted middle `<br>`, and one outdents without completing the block merge. Those are documented for the next increment rather than hidden.
