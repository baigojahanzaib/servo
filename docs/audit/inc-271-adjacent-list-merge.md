# inc-271: merge adjacent lists after deleting separating content

## Status

Implemented on `devin/inc-271-adjacent-list-merge` after [servo#715](https://github.com/baigojahanzaib/servo/pull/715) merged the prerequisite list-item deletion fix.

## Measured defect

WPT expects deleting a break between two adjacent lists of the same type to merge the lists:

```text
<ol><li>foo</ol>{}<br><ol><li>bar</ol>
=> <ol><li>foo</li><li>bar</li></ol>
```

Servo can delete the separating break after inc-269, but leaves two adjacent `<ol>` elements. Mixed `<ol>`/`<ul>` cases must remain separate.

## Diagnosis

`delete_the_selection` has spec steps 36-37 marked TODO. After block merging, the spec repeatedly finds an inclusive ancestor list whose next sibling is the same type of list in the same editing host, moves all of the sibling list's children into the ancestor list, and removes the empty sibling.

## Fix under test

Implement the adjacent-list merge loop for ordered and unordered lists, preserving ranges while moving children.

## Exact-release validation

Manual probes:

```text
same-type ol: merges to one list
first list id/class attributes survive; second list attributes are dropped with its wrapper
same-type ul: merges to one list
mixed ol/ul: remains two lists
three adjacent same-type lists: merge recursively into one list
```

Full generated real-WPT comparison:

```text
delete:
  before: 7842 assertions, 7716 passing / 126 failing (exact inc-270 baseline)
  after:  7842 assertions, 7736 passing / 106 failing
  fixed: 20, new failures: 0

forwarddelete:
  before: 7491 assertions, 7382 passing / 109 failing (inc-268 baseline; inc-269/270 do not affect forwarddelete)
  after:  7491 assertions, 7389 passing / 102 failing
  fixed: 7, new failures: 0
```

The fixed assertions cover adjacent-list breaks, list-boundary range selections, nested-list boundaries, and same-type ordered/unordered list merging. Twenty delete and seven forwarddelete stale WPT expectations were removed.
