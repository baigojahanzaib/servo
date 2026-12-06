# inc-459: option disabled state coverage

## Outcome

Native option disabledness needed no new engine fix: the generic disabled-state mechanism already reflects computed `ElementState::DISABLED` for `<option>`. This increment adds regression coverage for a disabled datalist option, dynamic re-enablement, and explicit `aria-disabled=true`.

## Validation

`cargo test -p servo --test accessibility test_accessibility_option_disabled_state --release -- --exact --nocapture`

passes on macOS arm64.

## Limitation

Only direct option disablement and ARIA disablement are covered here because persistent visible select listbox option rows do not yet exist. Optgroup-inherited disablement should be verified once the listbox rendering architecture in inc-457 is implemented.
