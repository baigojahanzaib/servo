# Increment 363 — forward contenteditable selection serialization

## Finding

AccessKit text positions must target `TextRun` nodes. Contenteditable light-DOM text was
previously serialized as static `Label` text, so even a perfectly resolved document selection
could not be represented for assistive technology. Editable text is not static text: inside an
editing host it is the text interface's content and must be exposed as text runs.

The contenteditable host also remained a generic container. AccessKit consumers only expose
document text operations on recognized text inputs (or on document-like/label roots with text
runs), so setting a raw selection on the generic host would still not make the host a usable
text interface.

## Mechanism

Contenteditable editing hosts without a more specific explicit role now serialize as
`MultilineTextInput`, matching Chromium's multiline-contenteditable text-area semantics.
Meaningful light-DOM text inside an editing host serializes as `TextRun` rather than `Label`.

The layout-visible document selection is resolved while layout still has trusted DOM node
identity:

1. Direct character-data endpoints are converted from DOM UTF-16 offsets to UTF-32 offsets in
   their text node.
2. Element-boundary endpoints are resolved to the nearest adjacent text position: before the
   first text in the following child subtree, or after the last text in the preceding child
   subtree when no following child exists.
3. The ordered flat-tree endpoints are paired with the document selection direction so backward
   selections keep the correct AccessKit anchor and focus.
4. During accessibility serialization the host maps the trusted text-node endpoints to their
   `TextRun` AccessKit node IDs and converts UTF-32 offsets to grapheme indices in the serialized
   text.

## Validation boundary

Linux runtime accessibility tests cover:

- a caret inside one text node;
- backward selection direction;
- selections spanning multiple text nodes;
- an element-boundary caret resolved into the following text run;
- existing contenteditable value actions and text-input selection regressions.

This is Linux engine validation only. It is not native macOS VoiceOver validation.

## Remaining limitations

An empty editing host still has no DOM text node to target. AccessKit requires positions to name
`TextRun` nodes, so empty-host carets need a synthetic empty editable text run (or an equivalent
consumer/platform contract) before they can be represented. Selection endpoints inside non-text
replaced content, `<br>` boundaries, transformed/white-space-collapsed text mismatches, and
selections crossing outside the editing host also need follow-up mechanism work. Dynamic changes
of an ancestor's contenteditable state may additionally need subtree role redamage so descendant
text roles are recalculated even when the descendants themselves did not mutate.
