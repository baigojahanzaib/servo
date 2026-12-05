# Increment 364 — reverse contenteditable selection actions

## Finding

AccessKit `SetTextSelection` positions contain AccessKit node IDs. Script cannot interpret those
IDs: by the time accessibility actions are queued for script, the layout-side mapping from
AccessKit IDs to trusted DOM nodes is otherwise lost. Native text controls avoid this because
their selection is control-owned and grapheme offsets are sufficient; contenteditable selections
need DOM text-node boundary points.

## Mechanism

Translate document text selections in layout, while the accessibility tree still owns the ID
mapping:

1. Confirm the action target is a contenteditable editing host.
2. Resolve anchor and focus `TextPosition` node IDs to their trusted DOM text nodes.
3. Convert AccessKit grapheme indices back to UTF-32 offsets in the serialized text.
4. Confirm both positions are inside the target host's accessibility subtree, preventing a stale
   or malformed action from moving the document selection through an unrelated text node.
5. Carry the trusted endpoints beside the script action. Script converts them back to UTF-16
   selection boundary points and calls the document selection's normal anchor/focus path, so
   direction, selectionchange notification, rendering state, and accessibility damage all use the
   same mechanism as other selection mutations.

## Validation boundary

A Linux runtime accessibility test forwards a backward `SetTextSelection` action to a
contenteditable host and verifies through script that the DOM selection anchor/focus nodes and
UTF-16 offsets are correct, including a combining-mark/astral-plane grapheme boundary case. Compile validation passes with the standard Servo accessibility
configuration. This is not native macOS VoiceOver validation.

## Remaining limitations

The reverse mapping shares the forward mapping's serialized-versus-DOM text limitation for
transformed or white-space-collapsed text. Empty-host positions still depend on the missing
synthetic empty editable text run described in increment 363.
