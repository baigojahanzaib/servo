# inc-390: vertical writing modes and orthogonal flows

## Exact pin

Servo parses and computes `writing-mode:vertical-rl`, but ordinary vertical text still receives horizontal physical geometry. Direct absolutely positioned probe (`font:20px sans-serif; line-height:1.15`):

```text
wm=vertical-rl,width=94.38333333333334,height=25,cssw=92.3833333333333px,cssh=23px
```

A normal-flow control also produced `width=92.38333333333334,height=23`. Those are the horizontal-layout dimensions: the text advance remains physical width and the line height remains physical height.

The mechanism is not a disabled shell preference. Feather explicitly enables both `layout_css_writing_mode_enabled` and `layout_css_writing_mode_text_orientation_enabled`.

## Mechanism

The missing layer is orthogonal-flow layout. `components/layout/positioned.rs` has an explicit TODO at the point where an absolutely positioned box creates the containing block for its children:

```rust
// TODO: https://drafts.csswg.org/css-writing-modes/#orthogonal-flows
```

The surrounding absolute-layout code computes logical sizes in the element's writing mode, but converts the resulting logical content rect with `content_rect.as_physical_deprecated(containing_block)`, using the parent containing block's writing mode. For a vertical child of a horizontal parent this exactly explains the probe: logical inline/block sizes are correct in shape but are mapped to the wrong physical axes.

This is broader than WebVTT. It is the direct blocker for vertical WebVTT cues documented in inc-388, because vertical cues create exactly this orthogonal-flow case inside horizontal media controls.

## Scope

Do not fix this with a WebVTT-specific transpose. Correct implementation needs orthogonal-flow containing-block size conversion, logical/physical coordinate conversion, and validation of horizontally and vertically flipped modes. Relevant starting points:

- `components/layout/positioned.rs` (`layout_as_absolute` and orthogonal-flow TODO)
- `components/layout/geom.rs` (`LogicalRect::as_physical*`, axis transposition and flipping)
- `components/layout/flow/same_formatting_context_block.rs` (in-flow logical-to-physical conversion)

## Validation fixtures

- `/home/ubuntu/wltest/vwriteprobe2.html` — absolute vertical probe
- `/home/ubuntu/wltest/vwriteprobe3.html` — normal-flow vertical probe
