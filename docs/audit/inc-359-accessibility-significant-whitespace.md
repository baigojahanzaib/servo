# Increment 359: significant whitespace visibility

## Finding

Hiding every whitespace-only text node removed formatting noise, but it also removed significant spaces between inline elements. For example a link containing `News`, a whitespace-only sibling text node, and `and updates` serialized as `Newsand updates` because the whitespace node was hidden even though layout gave it a nonzero inline box.

Whitespace-only nodes are not all noise. Leading and trailing formatting whitespace generally has no rendered bounds and should remain hidden, while whitespace preserved between inline siblings can have a measurable box and is required for correct accessible names.

## Change

Whitespace-only DOM text now uses `TextRun` rather than `Label`; meaningful static text remains `Label`. During layout serialization, a whitespace-only text node is exposed when it has nonzero rendered bounds. If white-space collapsing removed the exact characters from the transformed text run but the inline box remains, the node exposes the single significant space represented by that box.

The whitespace tests now assert the bounds-based behavior explicitly. Leading and trailing whitespace without rendered bounds is hidden; inter-inline whitespace with rendered bounds remains visible. The final mutation expectation is also corrected to CSS collapsing behavior: adjacent collapsible spaces across the inline boundary produce a single rendered space.

## Validation

On the Linux development VM, these tests passed individually:

- `test_accessibility_only_irrelevant_whitespace_hidden_static`
- `test_accessibility_only_irrelevant_whitespace_hidden_mutation`
- `test_accessibility_static_text_is_exposed`

No native macOS validation is claimed.
