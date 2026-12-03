# inc-284: forwarddelete non-editable block islands

## Measured defect

inc-280 made direct non-editable islands atomic, but nested/block islands are still descended into during the forwarddelete end-node scan. WPT expects the island to be removed atomically and following editable content to participate in the boundary merge.

Examples:

- `<p>abc[]</p><ul contenteditable="false"><li>def</li></ul><p>ghi</p>` should become `<p>abcghi</p>` or `<p>abcghi<br></p>`
- `<ul><li>abc[]</li><li contenteditable="false">def</li><li>ghi</li></ul>` should become `<ul><li>abcghi</li></ul>`

Current output leaves the non-editable island unchanged.

## Experiment under validation

When the end-node scan reaches a non-editable HTML element, remove it atomically and continue scanning at the same child index. Unlike invisible nodes, this removal is intentional even if no visible target follows; inc-280 established that forwarddelete removes non-editable islands atomically.

Validation requires the full matrix because the scan is shared by tables, lists, and ordinary block boundaries.


First manual validation fixed the direct non-editable list and nested-list cases, but exposed two missing pieces: an editable wrapper left empty by removing the island must be cleaned up, and scanning must continue into following content after the island's subtree is exhausted. The refined experiment removes empty editable ancestors and then re-runs forwarddelete at the unchanged caret. This is finite because each recursion removes at least one island element.


The first full matrix fixed all five target assertions but caused sixteen harness regressions. Diagnosis: the end-node scan can climb outside the editing host while looking for a visible target, and the unguarded removal treated ordinary non-editable harness/sibling elements outside the host as islands. The removal is now restricted to descendants of the original editing host and excludes nested editing hosts. This is exactly why full-matrix validation was required before opening a PR.

## Exact validation

| matrix | before | after | result |
| --- | ---: | ---: | --- |
| delete | 7784/7842 | 7784/7842 | unchanged |
| forwarddelete | 7443/7491 | 7448/7491 | five compare-innerHTML assertions fixed, zero regressions |
| insertText | 3008/3009 | 3008/3009 | unchanged |

The fixed assertions are the five nested/block non-editable-list cases enumerated above. Exact passing expectations were pruned from `tests/wpt/meta/editing/run/forwarddelete.html.ini`.
