# Increment 137: accessibility character geometry

## Finding

Static and user-agent text exposed segmentation, selections, bounds, and direction, but did not expose per-character positions or advance widths. AccessKit consumers use those optional vectors for text hit-testing, magnification, and highlight cursors.

## Change

Simple horizontal left-to-right text now serializes AccessKit character positions and widths from shaped glyph advances, including justification adjustments for word separators.

The implementation is deliberately conservative. Geometry is only exposed when the entire text node is represented by one horizontal LTR fragment, the text contains one Unicode scalar value per grapheme cluster, and shaping maps exactly one glyph to each scalar. Ligatures, complex shaping, mixed bidirectional text, multi-fragment wrapping, and vertical text leave the optional properties unset rather than exposing misleading geometry.

## Verification

Release build on macOS arm64: `test_accessibility_text_character_geometry` verifies vector lengths, monotonic positions, positive widths, and consistency with the serialized text bounds.

## Remaining gaps

Multi-line text, text split across font/inline fragments, grapheme clusters containing multiple scalars, ligatures, RTL/bidi text, vertical writing modes, newline geometry, and line-breaking object metadata remain unsupported.
