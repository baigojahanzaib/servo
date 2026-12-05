# inc-373: CSS containment audit

## Question

Does the CSS `contain` property affect layout in Servo, and can
`content-visibility: hidden` rely on existing size-containment machinery?

## Evidence

Exact Linux release probe (`contain-size.html`) compared a `contain:size`
parent with an uncontrolled parent. Both contained an 80px-high child:

```text
{"id":"s","height":80,"width":100,"childHeight":80}
{"id":"c","height":80,"width":100,"childHeight":80}
```

The `contain` property is also absent from the computed-style serialization in
this build. Source inspection shows why:

```text
vendor/stylo/stylo_static_prefs/preferences.toml:
"layout.css.contain.enabled" = false
```

The longhand itself is behind `servo_pref = "layout.css.contain.enabled"`.
Even if the preference were enabled, Servo layout has no `get_contain()` /
effective-containment consumer, so size containment is not implemented in
layout. Stylo's Gecko-only style adjustment for `content-visibility` adds
layout/paint/size/style containment bits, but those bits currently have no
layout effect in Servo.

## Conclusion

CSS containment is effectively absent in Servo: disabled by default at parsing
and unimplemented in layout. The merged `content-visibility: hidden` paint
suppression therefore remains a partial correctness implementation; it cannot
yet provide the specification's size-containment/skipped-layout behavior.
Implementing generic size containment is a prerequisite for the full feature.
