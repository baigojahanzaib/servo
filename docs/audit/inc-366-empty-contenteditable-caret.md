# Increment 366 — empty contenteditable caret representation

## Finding

AccessKit text positions must target `TextRun` nodes. A truly empty contenteditable host has no DOM
text child, so neither forward caret serialization nor reverse `SetTextSelection` translation has a
valid text node to use. The host element boundary `(host, 0)` is the correct document-selection
boundary, but it cannot directly be an AccessKit text position because consumers require positions
to reference text runs.

## Mechanism

An empty contenteditable editing host exposes one synthetic empty `TextRun` child. The node is
synthetic rather than DOM-backed because it represents the editable caret insertion point, not
document content. It exists only while the editing host has no DOM children; when real content is
inserted the normal DOM-driven child synchronization removes it, and when all content is removed it
is recreated.

Forward selection resolution treats an otherwise unresolvable boundary directly in the editing
host as the host boundary at offset zero. During serialization that position is mapped to the
synthetic empty text run at character index zero.

Reverse action translation performs the inverse while layout still owns the accessibility ID
mapping: a position on the synthetic empty text run is translated to the trusted host DOM node at
child offset zero. Script then uses the normal document-selection anchor/focus mechanism.

## Validation boundary

Linux runtime accessibility tests cover:

- forward serialization of a caret in an empty plaintext-only editing host;
- reverse `SetTextSelection` into that host, verified through DOM selection state;
- removal of the synthetic node when real content is inserted and recreation when all content is
  deleted.

Compile validation passes. This is not native macOS VoiceOver validation.

## Remaining limitations

The synthetic text run currently represents only the childless empty-host case. Empty elements,
`<br>` caret placeholders, mixed replaced content, and caret geometry still need follow-up work.
The synthetic node has empty text segmentation data but no meaningful glyph geometry because there
is no text fragment; platform caret geometry should come from the host/caret layout path rather
than invented glyph metrics.
