# Increment 225 — spelling and grammar error flags

`aria-invalid="spelling"` and `aria-invalid="grammar"` now expose their dedicated AccessKit error
flags in addition to the corresponding `Invalid` enum values, preserving the distinction for
platforms that surface spelling and grammar errors separately.
