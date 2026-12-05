# inc-456: option accessibility labels

## Outcome

`<option>` accessibility nodes now receive a native accessible label computed from the light DOM: a non-empty `label` content attribute wins, otherwise descendant text is whitespace-normalized. This direct computation is necessary because hidden datalist options have no rendered text descendants available to the generic name-from-contents path.

Option child mutations and nested character-data edits now damage the option accessibility node, so label text does not go stale when script edits a hidden suggestion. Explicit ARIA names still take precedence through the existing accessible-name path.

## Validation

`cargo test -p servo --test accessibility test_accessibility_datalist_combobox --release -- --exact --nocapture`

passes on macOS arm64. Coverage includes the initial hidden datalist option label, adding and removing a `label` attribute, and replacing descendant text.

## Evidence and limitation

The initial implementation exposed initial labels but failed the descendant-text mutation regression: after `textContent = 'Lyon'`, the accessibility node still reported `Paris`. The reason was missing invalidation, not text collection. Routing the existing option text-change hooks into accessibility damage fixed that specific failure.

Chromium headless CDP evidence shows closed display-none datalists/options as ignored rather than exposed renderer nodes; Servo currently serializes them as hidden nodes. This patch therefore does not claim exact hidden-tree parity with Chromium. It corrects the native label and invalidation semantics for the datalist/option nodes Servo already exposes, and it prepares correct naming for future visible listbox-option serialization.
