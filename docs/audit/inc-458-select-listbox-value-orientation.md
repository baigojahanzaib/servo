# inc-458: select listbox value and orientation

## Outcome

Listbox-shaped native selects now match their control semantics more closely:

- `Role::ListBox` exposes implicit vertical orientation.
- ARIA orientation defaults are serialized for menu, menu bar, tab list, toolbar, and tree roles in addition to the existing slider and scrollbar defaults. Treegrid remains undefined, matching Chromium evidence.
- comboboxes expose the implicit closed `expanded=false` state when explicit/native expanded state is absent.
- the selected-option text value is serialized only for the closed combobox shape, not for listbox shape.
- live shape mutations clear or restore the value as the same element changes between combobox and listbox.

## Chromium evidence

A headless Chromium CDP probe of visible selects showed:

- `<select multiple>` and `<select size=2>` expose role `listbox`, vertical orientation, multiselectable state as appropriate, and no string value.
- a closed size-one select exposes role `combobox`, expanded false, and the selected option as its value.

A second Chromium probe showed implicit orientation values: listbox/menu/tree vertical; menu bar/tab list/toolbar horizontal; treegrid undefined. The probe also showed Chromium using popup type `menu` for the native closed select. Servo intentionally retains implicit `listbox` popup semantics from inc-353 because WAI-ARIA defines that default for role `combobox`; this patch does not reopen that spec/Chromium divergence.

## Validation

Exact release-mode tests pass on macOS arm64:

- `test_accessibility_select_listbox_semantics`
- `test_accessibility_select_value_and_mutation`
- `test_accessibility_slider_orientation`
- `test_accessibility_widget_orientation_defaults`
- `test_accessibility_datalist_combobox`

## Remaining limitation

This corrects closed/default host metadata only. Visible listbox option rows still do not exist because the persistent listbox rendering shape is unimplemented; that architecture is banked in inc-457. Live native-select open-state serialization and datalist popup open-state ownership remain separate follow-up work.
