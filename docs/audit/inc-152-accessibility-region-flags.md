# Increment 152: live-region flags

`aria-busy`, `aria-atomic`, and `aria-modal` now serialize to AccessKit busy/live-atomic/modal flags, with false or missing values clearing the flag. `test_accessibility_region_flags` covers initial true state and dynamic clearing. Remaining: full live-region announcement semantics and platform VoiceOver verification.
