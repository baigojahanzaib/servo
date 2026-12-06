# inc-463: multiple size-one select picker suppression

`<select multiple size=1>` is listbox-shaped for accessibility and control-shape purposes, so trusted activation no longer opens the transient embedder picker. This corrects the display-size-only guard from inc-462; persistent row interaction remains the rendering-architecture work in inc-457.

Validation: `test_accessibility_select_listbox_activation_does_not_open_picker` passes in release mode on macOS arm64 for `multiple size=1`.
