# inc-332: break deletion inside inline wrappers around blocks

## Measured defect

```text
<div><font><table><td>a</table><br>{}<br><table><td>b</table></font></div>
<div><font><table><td>a</table>{}<br><br><table><td>b</table></font></div>
```

Collapsed backward/forward deletion between consecutive breaks was a no-op. WPT expects exactly one break to be deleted.

## Mechanism hypothesis

The breaks are direct children of an inline legacy formatting wrapper (`font`), but that wrapper directly contains block-level tables. The backward scan only treats a child break as an atomic deletion target when its parent is a block node. The forward scan reaches the generic inline-node early return before its atomic child-break step. Thus both scans classify the position by the wrapper's inline display type even though the local content structure is block-level.

## Fix

Recognize inline nodes that directly contain block children. For a child `br` in such a wrapper, bypass the inline no-op/block-only restriction and use the normal atomic break-deletion path.

## Validation

Exact release validation at the rebased commit:

- delete: 7834→7835 passing assertions; exactly the target fixed; zero regressions
- forwarddelete: 7482→7483 passing assertions; exactly the target fixed; zero regressions
- insertText: unchanged at 3008 passing assertions; zero regressions

The parallel validation harness attempt was discarded because concurrent Feather instances produced zero-result shards; final evidence is from the proven serial full-matrix harness.
