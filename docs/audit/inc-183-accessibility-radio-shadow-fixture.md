# inc-183: radio groups in shadow trees

## Increment

Added a regression fixture for native radio grouping across author shadow roots. Two radios inside the
same shadow root group together, while a light-DOM radio with the same non-empty name remains a singleton
because HTML radio groups are scoped by tree root.

## Verification

Release accessibility tests on macOS arm64:

- `test_accessibility_native_radio_groups_shadow_roots`: PASS.
- `test_accessibility_native_radio_groups`: PASS.

This closes the shadow-root regression-fixture gap left by inc-182. Real VoiceOver group navigation remains
unverified on this VM.
