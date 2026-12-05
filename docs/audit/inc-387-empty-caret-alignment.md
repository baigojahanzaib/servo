# Increment 387: empty editable caret alignment

## Problem

Synthetic insertion-point geometry for an empty contenteditable host always used the content-box inline-start edge. `text-align:center`, `text-align:right`, and `text-align-last` therefore had no effect on the caret position exposed to assistive technology, even though inline layout uses those properties to position a zero-length line.

## Mechanism

The empty-editable insertion bounds now use the same alignment resolution shape as inline layout:

- `text-align-last` overrides `text-align` for the empty first/last line, with `justify` degenerating to start;
- physical `left` and `right` are resolved through the writing mode's line-left/inline-start relationship;
- `text-indent` resolves against the host's content inline size;
- a zero-length line uses the full content inline size for end alignment and half the remaining inline extent for center alignment, clamped the same way as inline layout;
- the resulting logical inline offset is mapped back through horizontal or vertical writing-mode direction.

This does not invent a line fragment and does not attempt float avoidance. It aligns the logical empty insertion line within the host content box.

## Validation

Linux validation, not native macOS VoiceOver validation:

- `cargo check -p servo --no-default-features --features harfrust` passes;
- `test_accessibility_empty_contenteditable_text_alignment_geometry` passes for center, right, center with text indent, and `text-align-last:end` overrides;
- `test_accessibility_empty_contenteditable_vertical_text_alignment_geometry` passes for vertical center alignment and a `text-align-last:end` override;
- existing horizontal/dynamic and vertical empty-editable insertion geometry tests pass unchanged.

## Remaining limitations

Floats, fragmented inline editing hosts, and complex line placement remain approximations because this synthetic empty-host geometry does not perform full inline layout.
