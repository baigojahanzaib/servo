# inc-355: accessibility native list positions

Status: fixed and validated end-to-end on Linux AT-SPI.

## Concrete defect

Chrome exposes list-set metadata for native HTML lists through AT-SPI object
attributes such as `posinset` and `setsize`. Feather exposed list items and
their marker style, but native `<ul>/<ol>` items had no inferred position and
list containers had no inferred size unless authors supplied explicit ARIA
attributes.

## Fix

Infer complete local list structure in the retained accessibility tree:

- group exposed `ListItem` nodes by their nearest exposed list container;
- expose zero-based AccessKit `position_in_set` for items without explicit
  `aria-posinset`;
- expose the inferred item count as container `size_of_set` when no explicit
  `aria-setsize` propagation already provides one;
- update the inference when list structure mutates.

Explicit `aria-posinset` remains author-controlled. Existing explicit
`aria-setsize` propagation also takes precedence over inferred native sizes.

Regression coverage exercises initial native positions/set size and mutation
after appending a list item.

## Validation

Exact validation output is `/home/ubuntu/wltest/inc355-atspi.txt`. Native list
items now expose one-based AT-SPI positions and inherited set size:

```text
list item '' ... attrs=posinset:1,setsize:2
list item '' ... attrs=posinset:2,setsize:2
```

Exact compile evidence: shell `cargo check` passed
(`/home/ubuntu/wltest/inc355-shell-check.log`) and the exact accessibility
test target compiled with `cargo check -p servo --test accessibility --features
bundled_freetype` (`/home/ubuntu/wltest/inc355-test-compile.log`).

Known adjacent adapter difference: the current AT-SPI adapter inherits
`setsize` onto descendant static text and does not expose `setsize` directly on
the container object. Chrome exposes the set size on list items and the list
container, but not on descendant text. That adapter filtering issue is separate
from this engine-side inference fix.
