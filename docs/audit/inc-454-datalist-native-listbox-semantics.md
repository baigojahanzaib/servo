# inc-454: datalist native listbox semantics

## Outcome

Hidden `<datalist>` and scoped `<option>` elements now carry their HTML-AAM native accessibility semantics: datalist serializes as `Role::ListBox`, while options in a select/datalist list context serialize as `Role::ListBoxOption` with native selectedness. A combobox input's implicit controls relationship resolves to the referenced hidden datalist node.

## Correction to inc-451

inc-451 said display-none datalists had no ordinary layout-backed accessibility node. Direct accessibility-tree evidence in the current tree refutes that premise: hidden datalist and option nodes are already serialized as hidden generic containers. The architectural problem was therefore narrower than virtual-node ownership for the closed control: the nodes existed, but they had generic roles and no native option state.

This does not solve open-popup ownership. Embedder-owned popup exposure remains a separate design problem.

## Mechanism

- `datalist` joins the native HTML element role map as `ListBox`.
- `option` is scoped by HTML-AAM's list-of-options context: descendants of `select` or `datalist` serialize as `ListBoxOption`; other option elements remain generic.
- Layout-safe option inspection reports native selectedness through the existing `HTMLOptionElement::selectedness_for_layout` snapshot.
- Explicit `aria-selected` continues to win; native selectedness is only the implicit fallback.
- `HTMLOptionElement::set_selectedness` now emits control-state accessibility damage so script-selected options update without an attribute mutation.

## Validation

Extended `test_accessibility_datalist_combobox` to assert:

- hidden datalist role is `ListBox`;
- hidden datalist option role is `ListBoxOption`;
- initial native selectedness serializes as `Some(false)`;
- the valid input's `controls` relationship resolves to the datalist node;
- assigning `option.selected = true` produces a subsequent update with `Some(true)`.

Regression command:

```sh
cargo test -p servo --test accessibility test_accessibility_datalist_combobox --release -- --exact --nocapture
```

Passed on macOS arm64.

## Remaining limitations

- This intentionally does not expose a Chromium-visible closed popup: the datalist remains hidden, matching Chromium's closed-tree behavior.
- Open suggestion popup ownership, keyboard interaction, and option actions remain embedder/input-control architecture rather than simple serialization.
- Option selectedness invalidation is now correct for direct selectedness changes; broader select-popup representation remains follow-up work.
