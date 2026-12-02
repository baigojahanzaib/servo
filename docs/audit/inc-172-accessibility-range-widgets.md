# Increment 172: range widget values

## Finding

Custom range widgets were still filtered out, and numeric serialization only understood text-input-backed native range controls. Custom `aria-valuenow`/minimum/maximum values and native `progress`/`meter` values therefore could not reach assistive technology.

## Change

ARIA `slider`, `spinbutton`, `scrollbar`, `progressbar`, and `meter` roles now map to AccessKit range roles; native `progress` and `meter` use the same roles. Range widgets serialize explicit finite ARIA numeric values, with native input/progress/meter values as fallback. Scrollbars, progress indicators, and meters receive the ARIA default 0–100 bounds when no author or native bounds exist. Indeterminate native progress (no parseable value attribute) intentionally has no numeric value.

## Verification

`test_accessibility_range_widget_values` covers custom slider/scrollbar values and bounds, `aria-valuetext`, native progress/meter values, and dynamic `aria-valuenow` mutation.

## Remaining gaps

Custom slider keyboard/pointer interaction, spinbutton increment behavior, meter optimum/high/low semantics, native progress/meter shadow structure, and orientation defaults for custom range widgets remain incomplete. `textbox`, `combobox`, and other input-role mappings still need contenteditable/value architecture before exposure.
