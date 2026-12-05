# inc-450: datalist combobox accessibility

## Evidence

HTML-AAM maps an `<input>` to the `combobox` role only when its type attribute
is in the Text, Search, Telephone, URL, or E-mail state and the control has a
suggestions source element. An unknown type falls back to the Text state, so
`type=bogus` is in scope. Other types, a missing `list` attribute, and a `list`
reference that does not resolve to a `<datalist>` remain ordinary text inputs.

HTML-AAM also maps a linked `<datalist>` to `listbox` and its suggestion
`<option>` elements to `option`, but a datalist is `display: none` in the user
agent stylesheet and Chromium does not expose the closed datalist popup as
listbox/option nodes in its accessibility tree. The closed-control mechanism is
therefore separable from the architectural question of representing the open
suggestion popup.

Chromium headless CDP probes on macOS showed:

- `text`, `search`, `tel`, `url`, `email`, and invalid-type text inputs with a
  valid datalist expose `combobox`, autocomplete `list`, and popup `listbox`;
- a text input with a missing datalist or no `list` remains `textbox`;
- Chromium currently also exposes `number list=...` as a combobox. That is
  broader than HTML-AAM and is not copied here.

## Implementation scope

This increment implements the closed-control semantics:

1. resolve the input's `list` reference through the layout-safe DOM snapshot;
2. require the target to be a `<datalist>`;
3. map only the HTML-AAM-scoped input types to `Role::ComboBox`;
4. expose native list autocomplete when the author did not declare a valid
   `aria-autocomplete` value;
5. keep the existing implicit combobox `listbox` popup semantics.

The hidden datalist/listbox/open-popup structure remains a separate design
increment because those nodes are not layout-backed flat-tree children and
require synthetic accessibility ownership.

## Validation

`cargo test -p servo --test accessibility test_accessibility_datalist_combobox --release -- --nocapture`
passes on macOS. Coverage includes valid datalist association, all scoped types
plus invalid-type fallback, out-of-scope number input, missing `list`, missing
datalist target, non-datalist target, explicit `aria-autocomplete` precedence,
and dynamic input `list`/`type` mutations.

## Remaining architectural limitation

The input records the native datalist id as a controls source, but the display
none datalist currently has no layout-backed accessibility node to resolve to.
Exposing datalist/listbox/options or the open suggestion popup requires a
separate synthetic accessibility-ownership design rather than ordinary flat
tree serialization.
