# Increment 129: select listbox accessibility architecture

## Finding

Native `<select>` elements expose the currently displayed value, but their `<option>` and `<optgroup>` children are not exposed as a listbox/collection. This is not merely missing accessibility serialization.

Servo's select implementation renders a UA shadow-tree control containing one text node for the selected value and a chevron. When opened, choices are packaged as `SelectElementOptionOrOptgroup` values and sent to the embedder for popup presentation. The real option/optgroup DOM elements are not rendered as flat-tree children, so the accessibility walker has no layout-backed child nodes from which it can serialize listbox options.

## Architectural implication

Correct listbox accessibility requires a rendering/embedding mechanism, not a small property patch. At minimum one of these mechanisms is needed:

1. expose closed selects as a combo box with synthetic or DOM-backed option children and selection state; or
2. render options in the UA shadow tree as real flat-tree children and serialize them as listbox options; or
3. specify embedder popup accessibility ownership and synchronize the open/closed state, active descendant, and selection between engine and embedder.

Each option has focus, mutation, selection, keyboard, hit-testing, and platform-popup consequences. Adding isolated `aria-selected` or option roles before choosing that structure would expose misleading partial semantics.

## Decision

Treat this as a larger selective-rendering/platform-popup design increment. Before implementation, the fleet should choose whether native select popups are engine-rendered or embedder-owned on each platform. On macOS, embedder-owned popup accessibility must be verified with VoiceOver; engine-rendered options need flat-tree representation first.

## Nearby tractable work

Text-range geometry (`character_positions` and `character_widths`), inherited language/text attributes, and ARIA tab/option roles with selection semantics are smaller accessibility increments, but option roles should wait for the select ownership decision if they are meant specifically for native `<select>`.
