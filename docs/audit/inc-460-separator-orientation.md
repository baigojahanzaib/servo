# inc-460: separator orientation

Splitter/separator widgets now expose implicit horizontal orientation when `aria-orientation` is absent. This extends the widget orientation defaults landed in inc-458; explicit orientation still wins.

Validation: `test_accessibility_widget_orientation_defaults` passes in release mode on macOS arm64.
