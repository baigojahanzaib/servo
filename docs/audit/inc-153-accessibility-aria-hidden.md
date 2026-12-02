# Increment 153: `aria-hidden`

## Finding

Servo exposed layout-driven `display: none` hidden state but ignored direct `aria-hidden`, so authors could not remove rendered content from the accessibility tree.

## Change

Elements with `aria-hidden=true` now serialize AccessKit hidden state unless already hidden by `display: none`. The declaring node carries the hidden flag; consumers treat its subtree as hidden. Mutating `aria-hidden` marks the whole subtree with layout accessibility damage so descendant text and geometry are refreshed when visibility returns.

## Verification

`test_accessibility_aria_hidden` covers initial hidden state, dynamic removal, and dynamic restoration.

## Remaining gaps

This does not implement focusable-inside-hidden validation or platform hit-test behavior beyond what AccessKit already derives from hidden state. Text mutations made while a subtree is hidden are refreshed on unhide through subtree damage, but nested independent hidden states still need broader regression coverage.
