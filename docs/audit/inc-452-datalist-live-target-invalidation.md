# inc-452: live datalist target invalidation

## Outcome

Implemented document-level dependency tracking for input `list` attributes so late insertion, removal, or replacement of a referenced `datalist` invalidates the dependent input's accessibility node. The input now changes from `Role::TextInput` to `Role::ComboBox` when its target appears, without mutating the input itself.

## Mechanism

- `Document` keeps a `datalist_id_listener_map` from atomized IDs to connected input elements whose nonempty `list` attributes reference those IDs.
- `HTMLInputElement` registers on bind to a document tree, unregisters on unbind, and re-registers when its `list` content attribute mutates.
- `Document::register_element_id` and `Document::unregister_element_id` damage every registered listener for that ID. This covers insertion and removal, and also duplicate-ID ordering changes because the first matching element can change even when another same-ID element remains.
- Damage is ordinary `AccessibilityDamage::Node` damage through `Node::add_pending_accessibility_damage_for_rooted_node`; no new accessibility update mechanism was needed.

## Test coverage

Extended `test_accessibility_datalist_combobox` so an initially unresolved input receives its target dynamically:

```rust
document.getElementById('missing').insertAdjacentHTML(
    'afterend',
    '<datalist id="late"><option value="Oslo"></option></datalist>',
);
```

The input is asserted as `Role::ComboBox` with `AutoComplete::List` after the tree update. The test then mutates the target ID away and back, verifying both unregistration and registration invalidation, before removing the target and asserting that the input reverts to `Role::TextInput` with no native autocomplete state.

Validation command:

```sh
cargo test -p servo --test accessibility test_accessibility_datalist_combobox --release -- --nocapture
```

Result on the Mac lane: passed, 1 test.

## Honest negative

The first dynamic test attempt did not reach DOM insertion: its JavaScript failed compilation because the Rust string escaping collapsed the backslashes around apostrophes inside the HTML string. That was a test-authoring error, not evidence against the listener mechanism. The committed test uses double quotes inside the HTML fragment.

## Remaining limitations

- This patch covers target identity availability for the closed control. It does not expose the closed `datalist` element or its options; that remains intentionally deferred per inc-451 because display-none datalists need virtual-node ownership and reconciliation.
- Popup opening, embedder-owned listbox exposure, and option actions remain architectural follow-up work.
- Shadow-tree-scoped datalist resolution is not expanded here; the layout lookup remains document-tree based, matching the current closed-control implementation.
