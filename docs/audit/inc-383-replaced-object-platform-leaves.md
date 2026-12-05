# Increment 383: Replaced-object platform-leaf text emission

## Finding

The earlier inline-fragment-only experiment in `inc-372` was architecturally wrong.
U+FFFC accessibility text positions are not merely copies of IFC object replacement
characters. WebKit's accessibility text walk classifies rendered replaced elements as
one object replacement character even when they are block-level, floating, or otherwise
out of flow. It uses `isRendererReplacedElement`, not atomic-inline fragment generation.

Chromium differs on macOS: `AXEmbeddedObjectBehavior` defaults to
`kSuppressCharacter` there, and Chromium's Cocoa text implementation obtains text with
embedded-object characters suppressed. Chromium instead relies on object-anchored
positions in its platform tree. WebKit is the better native macOS text reference here:
its AX text-marker walk emits U+FFFC for replaced content while keeping the object in
the accessibility tree. AccessKit's single `TextPosition(node, character_index)` model
also cannot represent a caret adjacent to an object in a parent unless that object owns
one logical text position, so suppressing the character would lose editable selection
endpoints in this architecture.

## Corrected mechanism

The fork therefore treats rendered replaced content and form-control-like objects as
platform leaves:

- the object itself carries `EmbeddedObjectTextUnit` and contributes exactly one U+FFFC
  to the containing editable text sequence;
- ordinary object role, bounds, geometry, name, and actions remain intact;
- descendants of the object are excluded from the parent's text sequence so labels or
  control contents are not counted twice;
- those descendants remain ordinary accessibility-tree children for object navigation;
- classification follows WebKit's `isRendererReplacedElement` model rather than CSS
  inline formatting. It includes media/images/widgets, progress/meter, form controls,
  legend/output/fieldset, and ARIA `role=img`; it intentionally does not use Chromium's
  broader exposing-platform rule that can represent arbitrary non-text objects as
  parent-text characters.

`<object>` remains conditional on a `data` attribute as a conservative approximation of
an actually embedded object rather than fallback content. `<audio>` remains conditional
on `controls`.

## macOS adapter consequence

`accesskit_macos` should not globally strip U+FFFC. Its existing compressed document
position model can continue to expose object-anchored document markers for static web
content, while editable text ranges consume the object's one logical character. This is
closer to WebKit text-marker behavior than Chromium's macOS suppression behavior.
Native VoiceOver validation is still required to decide whether attributed strings need
an explicit attachment representation in addition to the character.

## Validation

Compile validation passed on Linux with the lane's pinned native dependency setup.
Runtime coverage added in `components/servo/tests/accessibility.rs` verifies that a
block-level canvas remains a text unit and that an editable button is one platform-leaf
character whose descendant label is not double-counted in the parent's text range.
