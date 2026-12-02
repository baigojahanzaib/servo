# Increment 141: accessibility text-decoration propagation

## Finding

Accessibility initially read text decorations only from the text node's nearest flat-tree parent. CSS text decoration is not inherited as a computed property, but it does propagate visually through inline descendants; nested inline content therefore missed decorations that were painted.

## Change

Underline and line-through lookup now walks the text node's flat-tree ancestors and uses the decoration style/color from the ancestor that establishes each line. Propagation stops at atomic inline-level descendants such as inline-blocks, matching the painting rule for their contents.

## Verification

Release build on macOS arm64: `test_accessibility_text_decoration_propagation` verifies propagation through nested inline elements and exclusion inside an inline-block.

## Remaining gaps

Floating and absolutely positioned descendant exclusion is not yet modeled in this DOM-side lookup. Overline propagation and spelling/grammar markers remain open.
