# Increment 362: contenteditable selection architecture

## Finding

Contenteditable selection cannot be implemented as a small extension of the existing text-input path:

1. Native input and textarea selection is stored as one control-owned UTF-32 range and serialized onto the host against its single user-agent text run.
2. Contenteditable selection is a document selection whose endpoints are DOM/flat-tree boundary points. Those endpoints can be inside different text nodes, at element boundaries, or in an empty editing host.
3. `visible_range` is layout-visible but already normalized into flat-tree order. Serializing AccessKit `anchor` and `focus` correctly therefore also requires the document selection direction; treating the ordered endpoints as anchor/focus would invert backward selections.
4. Selection changes currently dirty rendering selection state, but they do not add accessibility damage for the editing host. Without that damage, a caret move can repaint without serializing a new accessibility tree state.

## Forward serialization design

Use the existing layout-visible selection as the source of truth. For each endpoint:

- if the container is a rendered text node, convert its UTF-16 boundary offset using the same conversion used by `selection_for_text_node`;
- if the container is an element boundary, resolve the boundary to the nearest rendered text position in flat-tree order, including the empty-host caret case;
- match the resolved DOM text node to its accessibility text-run descendant through the stable `OpaqueNode` mapping;
- convert the UTF-32 text offset to the grapheme index required by AccessKit;
- apply selection direction after collecting the ordered visible endpoints.

The editing host must receive accessibility damage whenever a selection enters, leaves, or moves within it. Clearing is as important as insertion: moving focus out of one editable host must serialize removal of its stale `text_selection` property.

## Reverse action design

`Action::SetTextSelection` cannot currently be reversed for contenteditable in script. Layout translates the action target from an AccessKit node ID to a trusted DOM node, but the `TextPosition` values inside the action still contain AccessKit text-run node IDs. Script receives only the host's opaque node and has no map from those inner IDs back to DOM text nodes.

The mechanism-level fix is to resolve text positions while the layout accessibility tree still owns the ID mapping: translate each position to a trusted DOM text node plus character offset before queuing the script action. Script can then convert that position back to a selection boundary in UTF-16 units and update the document selection. Element-boundary and mixed-node cases must be handled in the same translation layer rather than by per-control special cases.

## Validation boundary

This change implements the damage half of that architecture: selection boundary changes now mark the current editing host with accessibility `Node` damage, and the previous host is damaged as well when selection leaves it so stale state can be cleared. A regression test proves a contenteditable caret mutation produces an accessibility tree update; removing the damage call makes that test time out. Forward endpoint serialization and reverse action translation remain pending and still need focused caret, forward/backward selection, empty-host, and cross-text-node tests before completion is claimed.
