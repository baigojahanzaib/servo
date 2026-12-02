# Increment 119: accessibility text character lengths

## Finding

Accessibility text nodes exposed their rendered string value, but not the selectable character units required by AccessKit's text-range model. On macOS this left text-range-derived attributes such as character count and ranged string access without reliable data, especially for non-ASCII text where byte, UTF-16, and grapheme boundaries differ.

## Change

Rendered text nodes now serialize AccessKit `character_lengths` using ICU grapheme-cluster boundaries. Lengths are byte lengths as AccessKit requires; overly long combining sequences are split into representable chunks rather than panicking or corrupting the total byte length. Hidden or whitespace-only text clears the property.

This covers both user-agent control text (`Role::TextRun`) and static text (`Role::Label`) because both use the same rendered-text serialization path.

## Verification

Release build on macOS arm64:

- `test_accessibility_text_character_lengths` passes for `aé🦀` in both an input control and static paragraph text, expecting byte lengths `[1, 2, 4]`.
- Regression tests pass: static text exposure and numeric input values.

## Remaining gaps

- Word starts, character positions, and character widths are not yet serialized.
- Text controls still do not serialize caret/selection positions or handle `SetTextSelection` actions.
- Static paragraph text is exposed as a label node rather than a paragraph container with text-run children, so full document text-range semantics remain incomplete.
