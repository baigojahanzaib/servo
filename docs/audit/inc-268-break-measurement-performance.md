# inc-268: line-break measurement performance

## Status

Implementation in progress on `devin/inc-268-break-measurement-performance` after [servo#712](https://github.com/baigojahanzaib/servo/pull/712) merged inc-267.

## Measured cost

The inc-267 correctness fix removed the old contenteditable-toggle measurement hack, but extraneous-break measurement still performs synchronous layout work. Exact-release probes on the merged inc-267 binary:

```text
10 rows: about 8.5-15 ms
100 rows: 171-208 ms
500 rows: 4.37-4.47 s
```

The fixture places the caret at the start of the second row's second cell and runs one collapsed backward `delete`.

## Measurement-count evidence

A MutationObserver probe observing only `style` attribute mutations recorded 796 attribute mutations for 100 rows: four for essentially every first-cell `<br>`/parent `<td>` pair. Thus the cost is not primarily repeated measurement of the same break: even perfect caching leaves approximately one measurement per row. A per-node cache is not a complete fix, although it does eliminate a large duplicate-measurement fraction. Each measurement causes synchronous layout invalidation/reflow.

The current measurement does four style mutations per break:

1. set normalized height style on the reference element,
2. restore the reference style,
3. hide the `<br>` with `display:none`,
4. restore the `<br>` style.

## Rejected scrollHeight optimization

`scrollHeight` already reflects content height when a reference element has fixed height/overflow, so the reference-element normalization may be unnecessary. Servo probes on the inc-267 binary:

```text
visible middle break, plain fixed-height div:
  before: scrollHeight 40 / offsetHeight 10
  after hiding br: scrollHeight 20 / offsetHeight 10

trailing editable break, fixed-height div:
  before: scrollHeight 20 / offsetHeight 10
  after hiding br: scrollHeight 20 / offsetHeight 10
```

This initially made `scrollHeight` look promising, but the inter-block probe below refuted it: Servo `scrollHeight` does not shrink correctly in some block/margin configurations, so it cannot classify visible breaks reliably.

## Implemented optimization

One measurement optimization is implemented; a second was tested and rejected:

1. `scrollHeight` was rejected as a replacement for the reference-height measurement. Servo does not currently shrink scrollHeight correctly for inter-block break cases (`SH0/SH1 92/92` while offsetHeight correctly falls `92/56`; Chromium reports `92/56`). That misclassifies visible inter-block breaks as extraneous. The final implementation keeps reference-height normalization and offsetHeight measurement.
2. Measurement results are cached only for the duration of one synchronous editing command. Entries are keyed by opaque node identity and store a mutation generation. `Node::rev_version` advances that generation for real DOM mutations, while a suppression guard around the measurement transaction prevents measurement itself from invalidating other entries. The command-scoped guard prevents viewport and other non-DOM layout inputs from changing while cached results are live. This generation design is necessary because document-version validation cannot see past intervening measurements of other breaks; the first exact build showed no cache hits (still 199 measurements / 398 br mutations).

Instrumentation measured 199 extraneous-break measurements for 100 rows. Rows are measured in contiguous groups (row 1, row 0, then rows 2-99), so even version conservative caching should eliminate the duplicate measurement of each row. This does not solve the remaining one-measurement-per-unique-break cost.

## Exact-release results for the implemented optimization

With correct offsetHeight measurement plus the generation-aware cache, the 100-row probe performs 100 measurements instead of 199 (400 style mutation records instead of 796; both reference and break mutations are included again because scrollHeight was rejected). Exact-release performance improved from 171-208 ms to 105 ms at 100 rows and from 4.37-4.47 s to 2.30 s at 500 rows. Manual correctness probes for table backward deletion, flex placeholder preservation, forward-delete restoration, table selection, and trailing-break height all remain correct.

Exact real-WPT comparison against merged inc-267 is unchanged at every assertion:

- `delete`: 7842 assertions, 7681 passing and 161 failing in both builds; zero fixed and zero newly failing.
- `forwarddelete`: 7491 assertions, 7382 passing and 109 failing in both builds; zero fixed and zero newly failing.

No WPT metadata entries changed. This is a useful incremental fix but not the end of the performance defect: one synchronous measurement per unique break still scales poorly in large tables.

## Open questions

- Can visibility be derived from already-built layout/line geometry rather than destructive hide/measure/restore transactions? CSS phantom-line state already encodes part of the answer, but consecutive forced breaks interact nonlinearly.
- Can measurements be batched or scoped so one scan does not pay a full-document layout invalidation for every trailing table-cell break?
