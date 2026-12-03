# inc-272: forwarddelete grapheme clusters

## Status

Implementation in progress on `devin/inc-272-forwarddelete-graphemes` after [servo#716](https://github.com/baigojahanzaib/servo/pull/716) merged adjacent-list deletion.

## Measured defect

WPT expects forward-delete before a base character followed by combining marks to delete the whole grapheme cluster:

```text
fo[]o&#x308;bar => fobar
[]o&#x308;bar   => bar
```

Servo deleted only the base character's first UTF-16 code unit boundary and left combining marks behind, where they visually recombined with preceding text. Similar failures occur for multiple combining marks and pointed Hebrew text.

## Diagnosis

The forwarddelete implementation had the relevant spec logic marked TODO and always used `offset + 1`. DOM offsets are UTF-16 code units, while `unicode-segmentation` reports UTF-8 byte boundaries. Servo already carries UTF-16/UTF-8 conversion utilities and the `unicode-segmentation` dependency.

## Fix

Convert the caret offset to UTF-8, select the next UAX#29 extended grapheme-cluster boundary after it, convert that boundary back to UTF-16, and use it as the deletion end offset.

## Manual exact-release validation

```text
COMBINE true "fobar"
COMBINE2 true "fobar"
START true "bar"
HEBREW true "לוֹם"
```

These cover deletion of one or more combining marks and pointed Hebrew text.

## Full real-WPT validation

Exact-release generated `forwarddelete` matrix:

```text
before: 7491 assertions, 7389 passing / 102 failing (post-inc-271 baseline)
after:  7491 assertions, 7395 passing / 96 failing
fixed: 6, new failures: 0
```

The six fixed assertions are exactly the combining-mark and pointed-Hebrew cases. Their stale WPT expectations were removed.
