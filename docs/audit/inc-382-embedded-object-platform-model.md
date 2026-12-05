# Increment 382: embedded-object platform model evidence

## Finding

Chromium's accessibility text model distinguishes platforms. `AXEmbeddedObjectBehavior` defaults to exposing embedded-object replacement characters for Windows/ATK hypertext and suppressing them elsewhere, including macOS. On exposing platforms, the rule is broader than replaced media: an unignored non-text node that is not a child of a platform leaf is represented in its parent by one object replacement character. This includes semantically meaningful controls such as text fields and collapsed selects, while their internal implementation text remains hidden inside the platform leaf. Ignored generic wrappers still flatten their text into ancestors.

This means the fork's current media/canvas-oriented `EmbeddedObjectTextUnit` classification is intentionally narrower than Chromium's Windows/ATK model. Simply extending it to every non-text node would be wrong: textual nodes, ignored wrappers, descendants of platform leaves, and objects with real editable text need distinct treatment. Form controls are the clearest next candidate class, but they require platform-leaf semantics rather than the editing-deletion atomic-element list alone.

## Platform consequence

The fork currently exposes U+FFFC uniformly at the AccessKit consumer layer. That is a deliberate cross-platform text-position model, but it is not Chromium's default macOS behavior. Native macOS VoiceOver validation must decide whether `accesskit_macos` should consume these positions directly, suppress object characters in parent text while preserving object nodes, or use a platform-specific adaptation. Until that validation exists, broader form-control objectification should not be treated as unquestionably correct for the macOS lane.

## Source evidence

Inspect upstream Chromium `ui/accessibility/ax_node_position.cc` and `ax_position.h`: `AXEmbeddedObjectBehavior`, `IsEmbeddedObjectInParent`, `IsEmptyObject`, and atomic-text-field handling. This note is architectural evidence only; no implementation changed in this increment.

## Superseded by inc-374

Later WebKit evidence reversed the provisional caution above. The shipped fork design is in
`inc-374-replaced-object-platform-leaves.md`: WebKit emits U+FFFC for rendered replaced
content regardless of inline/block layout, and AccessKit's position model requires one
logical object character to round-trip editable caret endpoints. Form controls are safe to
include only because the consumer now treats the object as a platform leaf and excludes
its descendants from the parent's text sequence.
