# Increment 253: accessibility select activation

## Starting symptom

On the select fixture, direct `AXPress` on the closed web select (`AXPopUpButton`) returns success but does not open Feather's embedder dropdown. A real mouse click does open it.

## Browser baseline

Chrome exposes the closed select as `AXPopUpButton` with the selected value. `AXPress` opens the menu; option elements are actionable and pressing `Orange` round-trips the closed control value to `Orange`:

```text
popup title=Fruit choice value=Banana
open_error=0
node role=AXMenuItem title=Orange ... actions=AXCancel,AXPress,AXPick
orange_press=0
after value=Orange
```

## Root cause

Servo's accessibility click path used `fire_synthetic_pointer_event_not_trusted`. That is correct for script-like synthetic clicks, and `HTMLSelectElement::activation_behavior` intentionally refuses untrusted events so `element.click()` does not pop a picker. Assistive-technology activation is different: it represents user input and must run trusted activation behavior. Because the accessibility event was untrusted, the select activation behavior returned before `show_menu`.

## Implementation

Split the synthetic pointer helper into a trustedness-parameterized internal path. Preserve the existing untrusted method for script synthetic clicks, add an accessibility-specific trusted event path, and use it for AccessKit click/expand/collapse actions. This uses the normal click activation pipeline rather than special-casing select elements.

## Additional exposure defect found during verification

Even before event dispatch, the closed select's macOS node exposed no `AXPress` action (`popup_actions=` was empty). Layout only marked buttons, activation-capable inputs, and links as clickable. Native selects were missing even though they have activation behavior. The fix includes native enabled selects in click-action exposure. Both halves are required: expose `AXPress`, then dispatch it as trusted user activation.

## Release verification

Verified on the release build containing this change and the merged slider change. The popup now exposes `AXPress`; pressing it opens Feather's embedder dropdown; pressing `Orange` selects it and updates the closed popup value:

```text
popup title=Fruit choice value=Banana
popup_actions=AXPress
open_error=0
node role=AXList title= value= actions=
node role=AXCheckBox title=Apple value=0 actions=AXPress
node role=AXCheckBox title=✓ Banana value=1 actions=AXPress
node role=AXCheckBox title=  Orange value=0 actions=AXPress
node role=AXCheckBox title=  Lime value=0 actions=AXPress
orange_press=0
after value=Orange
```

Regression check: a page-script `element.click()` on the same select still does not open the picker; the tree contains only the closed `AXPopUpButton` with value `Banana` and no menu/list nodes. The trustedness split is therefore preserved.

Observed event detail: accessibility activation dispatches a trusted DOM `click` (`click:true`). Chrome's probe showed `mousedown:true mouseup:true click:true`. That lower-level pointer-sequence difference is a separate compatibility gap; it is not needed for select activation because activation behavior runs from `click`.

Remaining known issue: embedder dropdown options still reach macOS as `AXCheckBox` rather than menu/listbox option semantics, but they are actionable and selection round-trips.
