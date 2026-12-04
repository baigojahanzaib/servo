# inc-331: forward deletion exposing leading collapsible whitespace

## Measured defect

```text
<div style=white-space:nowrap>[]f\nbar</div>
```

Forward-deleting `f` left the newline as leading whitespace. Canonicalization serialized it as NBSP, producing `&nbsp;bar`; WPT expects `bar`.

## Mechanism

The newline is invisible once deletion exposes it at the start of a line in `white-space-collapse: collapse` mode. It belongs to the same deletion operation and should be removed as invisible source-formatting whitespace, not preserved as a visible non-breaking space.

A first implementation attempted this cleanup after `delete_the_selection` returned. Exact validation refuted it: deletion canonicalizes whitespace internally before returning, so the newline had already been rewritten as NBSP.

The target also does not use the same-text fast path. Because the selection starts at text offset zero, step 7 moves the start boundary to the parent before deletion. The general path deletes the selected prefix from the trailing text node and then canonicalizes the range boundaries. The final hook therefore runs after that prefix deletion and before step-27 canonicalization: if the trailing text node begins a line and starts with collapsible LF/CR characters, those characters are removed.

## Validation

The first refined full matrix validated the target but regressed seven space/NBSP cases. Those measurements are important: ordinary spaces exposed at a line start must still canonicalize to NBSP (`[]&nbsp; foo` and mirrors expect `&nbsp;foo`). The implementation is therefore narrowed to collapsible LF/CR source formatting whitespace only; it must not delete ordinary spaces or tabs. Exact trace evidence showed the timing precisely: pre-deletion canonicalization preserved the solitary newline (`replacement="\n"`), then deletion of `f` exposed it at the start of the block. The narrowed hook removed that LF before post-deletion canonicalization, after which canonicalization saw only `bar`.

Exact-commit full generated matrices compared with the post-inc-330 baseline:

| Suite | Baseline compare failures | inc-331 compare failures | Regressions |
| --- | ---: | ---: | ---: |
| delete | 7 | 7 | 0 |
| forwarddelete | 9 | 8 | 0 |
| insertText | 0 | 0 | 0 |

The only fixed row is the measured nowrap leading-newline forwarddelete case. Full logs are `/home/ubuntu/wltest/inc331full-{delete,forwarddelete,inserttext}-*.log`; the comparison transcript is `/tmp/inc331compare2.txt`.
