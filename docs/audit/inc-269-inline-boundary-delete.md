# inc-269: collapsed delete at inline-element boundaries

## Status

Implemented on `devin/inc-269-inline-boundary-delete`.

## Measured defect

WPT `delete` includes `"<span>foo</span>{}<span>bar</span>"`. Chromium and the expectation delete the final `o`, producing `<span>fo</span><span>bar</span>` and returning true. Servo returned false and left the DOM unchanged.

A reduced exact-release probe reproduced the defect:

```text
RET false
OUT <span>foo</span><span>bar</span> SEL DIV:1
```

## Diagnosis

The delete command's enablement check returned false whenever a collapsed range's start container was the editing host. The nearby comment explained that offset zero at the host has nothing before it, but the implementation did not use the offset. Positions such as `(editing host, 1)` do have editable content before them, even when that content is inside an inline element. This incorrectly disabled boundary deletion before executing the delete algorithm.

## Fix under test

For a collapsed range whose start container is the editing host, enable delete when the offset is nonzero and disable it at offset zero. The existing ancestor walk remains responsible for positions inside descendants.

## Exact-release validation

Manual probes:

```text
SPAN true <span>fo</span><span>bar</span>
EMPTY false (unchanged, offset zero)
BR0 false (unchanged, offset zero)
BR1 true; placeholder br remains as expected
OLBR true <ol><li>foo</li></ol>
OLBROL true <ol><li>foo</li></ol><ol><li>bar</li></ol>
```

Full generated real-WPT `delete` comparison against merged inc-267/268 baselines:

```text
before: 7842 assertions, 7681 passing / 161 failing
after:  7842 assertions, 7705 passing / 137 failing
fixed: 24
new failures: 0
```

The fixed assertions are the inline-boundary case, trailing breaks after lists, return values for adjacent-list boundary cases, mixed list-type boundary comparisons, and a block/br/block boundary comparison. Twenty-four stale WPT expectations were removed. Adjacent same-type lists still do not merge their items; that is the separate missing delete-command list-item behavior scoped for the next increment.
