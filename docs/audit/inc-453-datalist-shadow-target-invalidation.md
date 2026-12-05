# inc-453: shadow-scoped live datalist targets

## Outcome

Extended the inc-452 datalist dependency invalidation to shadow trees. An input inside a shadow root now tracks its `list` target even though shadow-tree element IDs are registered in the shadow root rather than the document ID map.

## Mechanism

- Inputs register their `list` dependency when bound to either a document tree or a shadow tree. Registration in a detached shadow tree is intentional: shadow ID maps are scope-local even before the host is connected, and the listener must already exist if the host later becomes connected without rebinding the shadow contents.
- The document remains the owner of the listener set, but damage is filtered by scope. Document ID registration damages only light-DOM listeners; `ShadowRoot` ID registration damages only listeners contained in that same shadow root.
- This avoids both missed invalidation inside shadow trees and cross-scope invalidation when the same ID exists in the document and in a shadow root.

## Validation

`test_accessibility_datalist_combobox_shadow_root` covers the important scoping case:

1. the document already contains a light-DOM datalist with ID `late`;
2. a shadow input with `list=late` initially remains `Role::TextInput`, proving that the light-DOM target does not leak into the shadow scope;
3. inserting a datalist with the same ID inside the shadow root changes the input to `Role::ComboBox` with `AutoComplete::List`.

Commands run on macOS arm64:

```sh
cargo test -p servo --test accessibility test_accessibility_datalist_combobox_shadow_root --release -- --exact --nocapture
cargo test -p servo --test accessibility test_accessibility_datalist_combobox --release -- --exact --nocapture
```

Both passed individually. Running multiple servo accessibility tests in one `cargo test` process can hit the existing global `Opts` reinitialization assertion, so exact one-test invocations are the reliable validation shape here.

## Remaining limitations

This does not expose closed datalist internals as listbox/options and does not implement open suggestion-popup ownership. Those remain governed by inc-451. Option-subtree mutation damage is still unnecessary until options have accessibility nodes whose data can change.
