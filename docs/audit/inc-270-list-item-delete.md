# inc-270: collapsed delete across list-item boundaries

## Status

Implemented on `devin/inc-270-list-item-delete` after [servo#714](https://github.com/baigojahanzaib/servo/pull/714) merged the prerequisite boundary-enablement fix.

## Measured defect

WPT expects backward delete at the start of a non-first list item to merge the items while preserving their visual line separation:

```text
<ol><li>foo<li>[]bar</ol>
=> <ol><li>foo<br>bar</li></ol>
```

Servo joins the items without the required `<br>`. Paragraph-containing variants must preserve their block structure rather than flattening or inserting a break.

## Diagnosis

The delete command has the relevant spec steps 14 and 15 marked TODO. Step 14 appends one or two temporary breaks to the previous item so inline content remains on separate visual lines after deletion. Step 15 clones the original range, deletes exactly the boundary between adjacent list items, then restores the original range. Deleting only the boundary prevents block children from being flattened incorrectly.

## Fix under test

Implement both missing steps for `li`, `dt`, and `dd`, using the editing spec's one-or-two-break rule and cloned-range restoration.

## Exact-release validation

Manual probes now match the WPT shapes:

```text
<li>foo</li><li>bar</li>               => <li>foo<br>bar</li>
<li>foo<br></li><li>bar</li>           => <li>foo<br>bar</li>
<li>foo<br><br></li><li>bar</li>       => <li>foo<br><br>bar</li>
<li><p>foo</p></li><li>bar</li>        => <li><p>foo</p>bar</li>
<li>foo</li><li><p>bar</p></li>        => <li>foo<p>bar</p></li>
<li><p>foo</p></li><li><p>bar</p></li> => <li><p>foo</p><p>bar</p></li>
<dt>foo</dt><dd>bar</dd>               => <dt>foo<br>bar</dt>
```

Full generated real-WPT `delete` comparison against the exact inc-269 baseline:

```text
before: 7842 assertions, 7705 passing / 137 failing
after:  7842 assertions, 7716 passing / 126 failing
fixed: 11
new failures: 0
```

The fixed assertions are exactly the measured ordered-list and definition-list item-boundary compare-innerHTML cluster. Eleven stale WPT expectations were removed. Adjacent same-type lists separated by a deleted break still do not merge into one list; that is the separate missing delete-the-selection steps 36-37.
