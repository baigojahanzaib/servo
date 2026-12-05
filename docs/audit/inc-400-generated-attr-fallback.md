# Increment 400: generated-content attr fallback

Chromium resolves `content: attr(missing, "fallback")` to the string fallback when the attribute is absent, while an existing attribute wins over the fallback. Servo now represents an optional string fallback in basic generated-content `attr()` items, resolves it during box construction, and exposes the resulting text through accessibility. Alternative-text `attr()` resolution uses the same fallback semantics.

Validation on Linux: compile passes and the focused generated-content attr-fallback accessibility test passes for both missing and present attributes.

Remaining limitation: typed `attr()` substitutions and non-string fallback grammar are not yet represented; unsupported forms remain parse-invalid rather than partially coerced.
