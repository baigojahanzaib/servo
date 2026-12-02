# Increment 121: accessibility text word starts

## Finding

Accessibility text exposed character lengths, but not word boundaries. macOS text-range consumers consequently lacked reliable data for word-oriented navigation and range queries.

## Change

Rendered text nodes now serialize AccessKit `word_starts` using ICU word segmentation. Byte offsets are converted into the same grapheme-cluster character indexes used by `character_lengths`. Whitespace-only boundary segments are not exposed as word starts; this matches AccessKit's guidance that separating whitespace is typically part of the preceding word.

AccessKit represents word-start indexes as `u8` values. Starts beyond index 255 cannot be represented and are omitted rather than corrupting the ordering or truncating them into incorrect low indexes.

## Verification

Release build on macOS arm64:

- `test_accessibility_text_word_starts` passes for static `one two` text, exposing only character index 4 as a word start.
- Regression test passes: `test_accessibility_text_character_lengths`.

## Remaining gaps

- Word boundaries are serialized per rendered text node and do not account for words split across element or text-run boundaries.
- Leading whitespace is treated like separating whitespace rather than as its own word.
- Character positions/widths, static document selections, `SetTextSelection`, line structure, and multi-run editing remain unsupported.
