# Increment 367 — contenteditable line-break selection endpoints

## Finding

Servo selection stringification already treats rendered `<br>` elements as newline characters, but
the accessibility tree exposed editable `<br>` elements as generic containers. AccessKit text
positions must reference text runs, so carets adjacent to line breaks had no valid editable text
endpoint. This is especially important for the common empty-line representation `text<br>`.

## Mechanism

A `<br>` inside an editing host is exposed as a `TextRun` whose value is `\n`. Forward selection
resolution treats it as a text-like leaf: a boundary before the break maps to character index zero
and a boundary after it maps to index one. Reverse `SetTextSelection` translation maps positions on
that text run back to the trusted `<br>` node; script then converts index zero/one into a boundary
before/after the `<br>` among its parent's children before applying the normal document selection.

## Validation boundary

Linux runtime tests cover forward serialization of a collapsed caret after `<br>` and reverse
`SetTextSelection` to positions before and after the break, verified as parent boundary offsets
one and two in `one<br>`.
Compile validation passes. This is not native macOS VoiceOver validation.

## Remaining limitations

Caret geometry for empty lines, whitespace collapse/text-transform offset mismatches, mixed replaced
content, and selections crossing outside a host still need follow-up work.
