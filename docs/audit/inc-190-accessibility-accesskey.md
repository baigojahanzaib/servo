# Increment 190 — accessibility access keys

The HTML `accesskey` attribute is now serialized into AccessKit `AccessKey` metadata, including
dynamic mutation. This exposes author-provided activation-key hints separately from ARIA
`aria-keyshortcuts` documentation text.

Verification: release accessibility coverage added for initial and mutated values.
