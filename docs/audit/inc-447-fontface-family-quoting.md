# Increment 447: FontFace family-name parsing

## Finding

`new FontFace(family, source)` interpolated `family` directly into a generated `font-family`
declaration. That treated the API string as CSS source rather than as the family-name string required
by the Font Loading API. Generic names, comma-containing names, CSS-wide keywords, empty names, and
names with significant whitespace became parse errors and produced `FontFace.status = "error"`.

Exact baseline release validation of `css/css-font-loading/fontface-invalid-family.tentative.html`
was **0/9** with a harness error.

## Implementation

The constructor/setter parsing path now serializes the API string as a CSS string before embedding it
in the generated `@font-face` rule. Stylo parses that string as one family name and canonicalizes its
serialization: valid identifier-shaped names serialize without unnecessary quotes, while names that
require quoting remain quoted. `FontFace.family` stores that parsed serialization separately from the
raw family-name string used internally for font loading.

## Validation

Exact release validation on Linux:

- `fontface-invalid-family.tentative.html`: **9/9 passing, harness OK**; its stale expectation is removed.
- `fontfaceset-check-error-status.html`: **1/1 passing** (unchanged).
- `fontface-descriptor-updates-2.html`: **2/3 passing**, unchanged from the pre-change baseline; the
  remaining third test is separate.
- `fontfacesetloadevent-constructor.html`: both constructor subtests pass (**2/2**); the harness-level
  unhandled rejection for an intentionally invalid `src` remains a separate pre-existing defect.
- No panic or critical failure appeared in the validation logs.


