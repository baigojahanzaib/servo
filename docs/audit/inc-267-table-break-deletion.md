# inc-267: table-cell line-break deletion and phantom caret placeholders

## Status

Implementation complete on `devin/inc-267-table-editing-invalidation`; exact-commit release validation is recorded below.

## Original measured defect

Exact-release probes on the post-inc-266 build:

```text
<table><tr><td>foo<br></td><td>[]bar</td></tr></table>
  -> <table><tbody><tr><td>foo<br></td><td>bar</td></tr></tbody></table>

<table><tr><td>foo<br></td></tr><tr><td>[]bar</td></tr></table>
  -> <table><tbody><tr><td>foo<br></td></tr><tr><td>bar</td></tr></tbody></table>
```

WPT expects the trailing `<br>` in the preceding cell to be removed.

## Diagnosis and rejected approach

The original hypothesis was incomplete layout invalidation inside table cells. Dirtying every element under the editing host did make deletion correct, but exact-release measurement rejected that approach:

```text
10 rows: 15.22 ms
100 rows: 967.67 ms
500 rows: >8 s
```

The same document's raw reflow cost was only `7.42 ms` at 500 rows, so repeated layout-based extraneous-break measurement dominates editing cost. Blanket subtree dirtying is correct but not a viable mechanism.

Further measurement showed the root cause was not primarily table invalidation. Caret placeholder boxes made otherwise phantom trailing-break lines contentful. In plain noneditable layout Servo already matched Chromium (`21 -> 21` for table trailing breaks), but editable layout measured `39 -> 21` because the caret placeholder itself contributed layout. Thus `<br>` nodes that Chromium treats as invisible were classified visible/non-extraneous.

## Mechanism implemented

1. Caret placeholders now distinguish text-control placeholders from editable-document placeholders. Text controls still need placeholders to be contentful for their internal layout; document editing placeholders are rendering aids and must not make phantom lines nonzero-height.
2. Empty editable text nodes are not an exception. Chromium measurements show that an empty text node inside a nested editable block remains zero-height (`H0-40`, same as noneditable), so caret placeholders must not make those nodes contentful either. Chromium's nonzero height for a wholly empty top-level editing host is separate editing-host behavior, not evidence that empty text nodes create lines.
3. Sole-child breaks in editable blocks are preserved as editing placeholders even when outside layout constraints (for example flex stretch) make their contribution invisible. This is broader than the written editing-spec exception for `li` and is required to preserve the step-40 placeholder `<br>` in empty flex items.
4. `forwarddelete` records invisible nodes removed while scanning for a visible deletion target. If no visible deletion is found, those nodes are restored; WPT comments explicitly require that an invisible table trailing `<br>` is preserved when forward-delete is a no-op.
5. Changing `contenteditable` still dirties the element subtree because caret-placeholder box construction depends on editability, and box damage propagation intentionally stops at independent formatting contexts such as table cells.

## Validation on the exact release build

Manual exact-release probes:

```text
TD same-row "<table><tbody><tr><td>foo</td><td>bar</td></tr></tbody></table>"
TD next-row "<table><tbody><tr><td>foo</td></tr><tr><td>bar</td></tr></tbody></table>"
TD no-br "<table><tbody><tr><td>foo</td><td>bar</td></tr></tbody></table>"
BRH 21 21 21 21
OUT <div id="f" style="display:flex"><span>abc</span><span id="s"><br></span></div>
FWD foo<table><tbody><tr><td>bar<br></td></tr></tbody></table>baz
```

The `BRH` clone measurements confirm that hiding trailing editable table breaks no longer changes layout. The flex output preserves the placeholder `<br>`. The first forward-delete output preserves the trailing `<br>` because no visible content was deleted. A separate `foo[]<br><table>` probe removes the invisible break and selects the table (`SEL DIV:1/DIV:2`), as WPT expects.

Exact-commit WPT validation used full delete/forwarddelete matrices. The forwarddelete `1001-2000` and delete `1001-2000` shards were rerun on the exact final binary; the remaining shards came from an adjacent binary differing only in the final step-11 restoration change. Compared with the inc-266 baseline:

```text
delete: 163 -> 161 failures
  newly passing: both table trailing-break backward-delete cases
  newly failing: 0
forwarddelete: 109 -> 109 failures
  newly passing/failing: 0 net; the two no-visible table trailing-break cases remain passing on the exact final binary
```

No stale WPT metadata entries were pruned by exact real-WPT evidence.

Text-control smoke validation remained nonzero (`input/textarea` heights `20/37`). A static wholly empty contenteditable host is still zero-height in Servo (`0`) while Chromium gives it a line height; that is a separate pre-existing editing-host layout defect because a host with no text node never had a caret placeholder even before this increment.

## Known remaining cost

Correctness improved without blanket invalidation, but extraneous-break measurement still performs synchronous layout queries. Exact-release measurements on the final build:

```text
10 rows: about 8.5-15 ms
100 rows: 171-208 ms
500 rows: 4.37-4.47 s
```

This is a real performance defect that must remain a follow-up increment. A naive per-node cache is not sufficient evidence of a fix: the cost may come from synchronous measurement against row-count-sized layout rather than repeated measurement of the same node. Any cache must also be invalidated by real DOM mutations while ignoring the measurement's own hide/restore transaction. A cheaper visibility mechanism or batched measurement is preferable.

## Caution

The inc264 baseline logs used for earlier regression comparison may include results from the temporary global whitespace-canonicalization experiment. No-`<br>` whitespace differences in that comparison are not necessarily regressions from inc-266.
