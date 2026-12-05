# Mixed generated-text character geometry

## Mechanism

CSS generated content containing both text and images is exposed as ordered virtual accessibility objects: text before an image, the image, then text after it. Those text objects are independent accessibility text runs. A single pseudo-element-wide concatenated character range cannot represent them because each run starts at offset zero and because image fragments are not characters in the exposed value.

Generated-content geometry collection now partitions matching text fragments at generated image fragments in fragment-tree order. Each resulting text segment is converted independently using the same conservative rules as single-node generated text: horizontal left-to-right text only, one glyph per Unicode scalar, and no vertically separated wrapped lines. Accessibility then assigns each geometry result to the corresponding non-image virtual node in sequence order.

Geometry remains optional and is withheld per segment when shaping or fragmentation is ambiguous; one unsupported segment does not prevent another simple segment from exposing exact geometry.

## Validation

`test_accessibility_generated_mixed_content_sequence` now verifies that both the `pre ` and ` post` virtual text nodes expose character positions and widths with the expected lengths, zero-based starts, monotonic positions, and positive widths while retaining the ordered text/image/text structure and dynamic-sequence reconciliation behavior.

## Remaining limitations

- Geometry is still withheld for complex grapheme shaping and generated text wrapped across multiple lines.
- Positions are scalar inline offsets, not transformed device-space rectangles; CSS transforms remain a separate accessibility-geometry problem.
- A pending generated image cannot split surrounding text until Servo creates its image fragment, so geometry ordering during the initial loading frame remains approximate.
