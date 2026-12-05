# Increment 427: generated-content alternative-text counters

## Finding

CSS generated content alternative text is the `<alt-text>` portion after `/` in the `content`
property. The CSS Content grammar permits strings, `attr()`, `counter()`, and `counters()` there,
and its examples explicitly use counters in alternative text. Servo previously rejected counter
functions after the slash during parsing; accessibility also had no way to resolve them because
counter resolution requires layout-time document-order state and custom `@counter-style` lookup.

Chromium headless CDP probes exposed counter-resolved generated alternative text, including a
zero value for a missing `counters()` use. That evidence matches the specification grammar and
the spec's counter-in-alt-text examples.

## Mechanism

The vendored style parser now accepts `counter()` and `counters()` on both sides of the generated
content slash. Quote operations remain invalid after the slash, matching the `<alt-text>` grammar.

During box construction, generated alternative text is resolved while `LayoutContext` is still
available. It uses the same document-order counter snapshots and custom counter-style resolution
as visual generated content, then stores the immutable resulting string on the pseudo-element's
`LayoutBoxBase`. Accessibility serialization consumes that stored string when the pseudo-element
box exists instead of trying to re-resolve counters after layout. The pre-existing string/`attr()`
accessibility path remains as a fallback for boxes that do not carry the layout-time payload.

Counter uses in alternative text participate in counter-use instantiation and generated
document-order invalidation. `counter-reset`, `counter-increment`, and `counter-set` remain inert
inside alternative text itself, as they are content items rather than properties.

## Limits

- Typed `attr()` remains outside this increment; the parser/data model exposes the existing basic
  name-plus-fallback form.
- Generated pseudo-elements using `display: contents` still do not have their own layout box in
  this architecture, so the stored-payload path cannot attach to them.
- This is Linux repo-side validation only; no native macOS/VoiceOver claim is made.

## Validation

Focused Linux accessibility coverage verifies:

- `counter()` in alternative text resolves using document-order counter state;
- missing `counters()` in alternative text exposes the instantiated zero value;
- changing `counter-reset` refreshes stored alternative text instead of exposing the stale value;
- existing string, empty-string, image, dynamic alternative-text, and `attr()` behavior remains
  covered by adjacent generated-content accessibility tests.
