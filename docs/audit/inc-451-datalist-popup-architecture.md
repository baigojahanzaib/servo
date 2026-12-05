# inc-451: datalist popup accessibility architecture

## Current state after inc-450

The input control now has correct closed-state semantics: valid text-family
inputs with a datalist serialize as `ComboBox`, expose implicit list
autocomplete, carry implicit listbox popup semantics, and record the datalist id
in the controls-id source list. `cargo test -p servo --test accessibility
test_accessibility_datalist_combobox --release -- --nocapture` passes on macOS.

The referenced datalist still does not resolve in `controls` because it is
`display: none` in the user-agent stylesheet and therefore has no ordinary
layout-backed flat-tree node.

## Relevant existing machinery

The accessibility tree already supports non-layout-backed virtual nodes:
`AccessibilityTree::create_virtual_node` allocates nodes not keyed by a DOM
opaque node, and generated marker/before/after text uses those nodes in the
child-reconciliation path. Empty editable controls likewise synthesize an empty
editable `TextRun` child. This means datalist exposure does not require a new
node-allocation mechanism.

The hard part is ownership and reconciliation, not node allocation:

1. which host owns the listbox node while the suggestion popup is closed;
2. whether the same node is reparented or recreated when the embedder-owned
   popup opens;
3. how option mutation damage reaches an input whose own attributes did not
   change;
4. how virtual children are represented in the normal prefix-preserving child
   reconciliation without destroying sibling layout-backed children.

## Chromium evidence

Closed-page Chromium probes expose the input as a combobox with autocomplete
list and listbox popup semantics, but do not expose datalist/listbox/option
objects for the closed popup. Therefore closed-state virtual listbox exposure
is required by HTML-AAM but is not necessary for Chromium alignment. The first
interoperability priority is the already-merged inc-450 control semantics.

## Proposed implementation order

1. Add layout-safe datalist inspection helpers in `ServoLayoutElement` that
   return ordered option values/labels for a valid suggestions source.
2. Decide ownership explicitly before coding:
   - closed popup: either no listbox child (Chromium-compatible) or a virtual
     listbox controlled by the input (HTML-AAM literal);
   - open popup: embedder-owned menu/listbox semantics, consistent with the
     select-popup ownership problem documented in inc-129.
3. If closed virtual exposure is chosen, generalize input child reconciliation
   with a dedicated virtual-child slot rather than reusing generated-content
   pseudo-element slots. The listbox should be stable across input updates and
   marked changed when option data changes.
4. Add dependency damage for mutations of the datalist/option subtree. Input
   attribute mutations alone are insufficient because inserting the datalist,
   changing its id, or editing options does not necessarily dirty the input.
5. Only then consider controls resolution. Once the datalist/listbox has a live
   accessibility node, the inc-450 controls-id source can resolve naturally.

## Honest negative

Do not implement datalist options by treating display-none DOM elements as
ordinary flat-tree children. They have no fragments or meaningful geometry, and
doing so would conflate hidden metadata DOM structure with rendered layout
structure. Virtual nodes are the correct mechanism if closed popup exposure is
chosen.
