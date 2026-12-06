# inc-486: open select popup accessibility ownership design

Date: 2026-12-06

## Question

When a native `<select>` dropdown popup opens, who exposes the option list to
platform accessibility, and how is it related to the closed combobox in the
web content accessibility tree?

This is the ownership decision inc-129 deferred and the last architectural
item of the select/datalist accessibility series. Everything else in the
series is implemented: persistent listbox rendering, keyboard, typeahead,
mouse drag, autoscroll, scroll geometry, active descendant, and option
metadata are merged through inc-485.

## Current state evidence

Engine side (servo, feather-engine):

- Closed selects serialize as `ComboBox` with the displayed value.
- Opening a dropdown packages options as `SelectElementOptionOrOptgroup` and
  sends an embedder control request; the engine does not serialize any open
  popup state. The combobox does not even gain expanded state while the popup
  is open.
- No virtual-node mechanism currently ties popup contents into the web
  accessibility tree.

Embedder side (feather shell-new, verified in `src/app.rs`
`draw_select_dropdown` on 2026-12-06):

- The dropdown is a custom egui `Area`/`Frame` widget, not a native macOS
  menu.
- egui-winit is built with the `accesskit` feature, so the dropdown is
  exposed through the shell chrome accessibility tree as generic egui
  widgets, in a separate tree from the web content, with no relationship to
  the combobox that opened it and no option/listbox roles beyond egui's
  generic widget semantics.

Chromium reference behavior: the open popup is part of the browser's unified
accessibility tree — the combobox expands and the popup listbox with options
appears as its child, selectable through the platform API.

## Options

### A. Status quo plus shell-tree polish (smallest)

Keep the embedder-owned egui popup in the chrome tree. Improve egui popup
semantics (listbox/option roles, selection states, typeahead). Engine marks
the combobox expanded while the control request is open.

Cost: small. Benefit: screen reader users can reach and operate the popup.
Divergence from Chromium: the popup is not a child of the combobox; the
relationship ATs use to announce "popup opened" and to move focus is absent,
and cross-tree focus/reading order is undefined.

### B. Engine-virtual listbox mirroring the open popup

The engine exposes a virtual listbox with option nodes parented to the
combobox while the embedder control request is open, mirroring the same
option data sent to the embedder, and the shell hides its egui popup from
accessibility. Option activation in the virtual tree routes back through the
embedder control API.

Cost: medium-large in the engine — needs virtual node ownership/reconciliation
(the same machinery inc-451 scoped for datalist), open/close synchronization,
action routing. Duplication risk if the shell forgets to hide its own popup.
Benefit: matches Chromium's unified-tree shape; datalist popups reuse it.

### C. Engine-rendered dropdowns

Render dropdown contents in the UA shadow tree like persistent listboxes and
drop the embedder popup entirely for dropdown selects.

Cost: largest — new overlay rendering, clipping, positioning, and input
routing in the engine; reverses the existing embedder-control architecture.
Benefit: single source of truth, no cross-process/tree synchronization at
all, and the inc-460+ persistent-listbox accessibility work applies directly.

## Recommendation

A then B, in that order.

A is a small pair of engine+shell patches that takes the popup from
semi-exposed generic widgets to operable listbox semantics, and the engine
expanded-state serialization is needed under every option anyway.

B is the correct end state for Chromium alignment and should be designed so
datalist suggestion popups reuse the same virtual-node machinery. C should
only be reconsidered if embedder-owned popups prove unworkable for focus and
 synchronization reasons; the cost of reversing the architecture is high.

## Proposed first implementable piece (part of A, engine-only)

~~Serialize expanded state on the combobox while the embedder control request
is open.~~ **Already implemented** — verified in tree on 2026-12-06:
`show_menu` sets `ElementState::OPEN` with accessibility damage, both
`cancel_embedder_response` and `handle_embedder_response` clear it with
damage, and the accessibility serializer maps it to combobox expanded state
(`accessibility_select_open_state`). The shell-side egui listbox semantics
polish (roles, selection, typeahead in the dropdown widget) is the remaining
part of option A and is feather-side work.

What remains genuinely open for the fleet decision is option B's virtual
listbox ownership versus accepting option A's cross-tree shape.
