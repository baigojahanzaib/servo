# Increment 111: accessibility select values

## Finding

`select` elements were exposed as `ComboBox` with a label but no value. Their user-agent shadow tree already contains the selected display text, but `ComboBox` is not a text-range container, so `accesskit_consumer` neither exposed that shadow `TextRun` nor derived a value from it.

## Implementation

After child/tree updates, combo boxes now aggregate visible descendant `TextRun`/`Label` values into their AccessKit `value`. This uses the same user-agent shadow text that the rendered select control displays, including the browser's `"N selected"` representation for multi-select controls. Because it is recomputed after subtree changes, shadow-text updates from selection changes reserialize the value without needing script-private selection state in layout.

## Verification

Release-build `test_accessibility_select_value_and_mutation`:

- initial `<option selected>Two</option>` exposes combo-box value `Two`;
- `selectedIndex = 0` produces updates whose final tree exposes value `One`.

The mutation can legitimately produce two accessibility updates because text content and layout geometry change separately; the test applies the ordered update sequence.

## Remaining gaps

- Option and optgroup elements are not exposed as listbox/options; the embedder menu remains the interactive selection surface.
- `active descendant`, expanded/collapsed state, position-in-set, and selected-option semantics are not serialized.
- Multiple-selection values currently rely on the shadow tree's display string rather than a structured selected set.
