# Increment 251: Strip formatting around table placeholder breaks

## Result

Fixed six measured table-row replacement cases across `insertText`, `delete`, and `forwarddelete`. The final emptied cell no longer retains a bold wrapper around its collapsed placeholder break.

Before:

```html
<td><b><br></b></td>
<th><b><br></b></th>
```

After, matching WPT:

```html
<td><br></td>
<th><br></th>
```

Chrome leaves these cells empty rather than inserting `<br>`, so this is WPT/spec-suite conformance rather than Chrome parity.

## Mechanism

Mutation probing showed that the original end-cell `<b>` remained and the collapsed `<br>` was inserted directly inside it during selection deletion. Wrapper stripping then ran after placeholder insertion, so the wrapper was no longer empty and was not stripped.

Deletion now strips empty inline wrappers before inserting the collapsed block-prop placeholder. A placeholder break is not content whose formatting needs preservation; inserting it before stripping otherwise defeats the strip step. The custom crossed-link handling retains its existing order because that logic intentionally relies on descendants being preserved when a crossed-out link is removed.

The reference implementation's ordering comment appears inconsistent with the WPT expectation for these table cases: inserting the prop first makes the inline wrapper non-empty, so the required strip can never happen. The implementation follows the measured WPT behavior.

## Validation

- Feather `cargo check`: passed in 15.82s.
- Feather release build: passed.
- Manual matrix:
  - `td` => `"<table><tbody><tr><td>a</td><td><b>B</b></td><td><br></td><td><br></td><td>e</td></tr></tbody></table>"`
  - `th` => `"<table><tbody><tr><th>a</th><th><b>B</b></th><th><br></th><th><br></th><th>e</th></tr></tbody></table>"`
- Real WPT `inserttext-probe.html`:
  - `?1-1000`: 1000/1000 passing, zero failures, no panic.
  - `?1001-2000`: 998/1000 passing; only the two pre-existing measured failures, no regressions.
  - `?2001-last`: 1003/1009 passing; exactly the two table compare-innerHTML assertions now pass, failures reduced from 8 to 6, no regressions.
- Real WPT `delete-probe.html`:
  - `?1-1000`: 985/1000 passing. Fourteen of fifteen failures were already expected in metadata; the remaining whitespace failure is an unrelated measured whitespace-canonicalization defect.
  - `?1001-2000`: zero unexpected failures relative to metadata.
  - `?7001-last`: 763/842 passing; all 79 failures matched existing metadata, zero unexpected failures, no panic. Exact table `td`/`th` compare-innerHTML assertions passed.
- Real WPT `forwarddelete-probe.html`:
  - `?1-1000`: 987/1000 passing; all failures matched existing metadata.
  - `?1001-2000`: one whitespace failure outside metadata, corresponding to the same unrelated whitespace-canonicalization cluster.
  - `?7001-last`: 437/491 passing; all 54 failures matched existing metadata, zero unexpected failures, no panic. Exact table `td`/`th` compare-innerHTML assertions passed.
- Removed six exact expected-FAIL metadata entries: two each in `inserttext.html.ini`, `delete.html.ini`, and `forwarddelete.html.ini`.

## Remaining active insertText compare-innerHTML clusters

1. Four flex/grid formatted replacement wrapper-order cases.
2. Two pre-line `abc []\n` whitespace cases.
3. One autolink/inline-boundary whitespace case.
