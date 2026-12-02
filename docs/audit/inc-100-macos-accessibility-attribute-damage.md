# Inc 100: macOS accessibility attribute damage

## Question

Attribute-only accessibility mutations were suspected to starve on a static page. A concrete case is an `<a>` element that initially has no `href` and later receives one from script: its accessible role must change from a generic container to a link and it must gain `Click`, even though this mutation need not create a display-list-only change.

## Root cause

Two pieces were missing:

1. `Element::attribute_mutated` recorded accessibility damage only for the `role` attribute. Accessibility properties also depend on attributes such as `href`, `disabled`, `aria-label`, `value`, and `type`.
2. Pending accessibility damage did not itself wake or schedule the HTML "update the rendering" path. A static page can therefore have damage queued in `Document::accessibility_data` with no timer, renderer tick, or display-list invalidation to cause the reflow that drains it.

## Fix

- Record `AccessibilityDamage::Node` for attribute mutations in general, not only `role`.
- Treat non-empty pending accessibility damage as a rendering-update requirement.
- When accessibility damage is recorded, set the script thread's current-turn rendering-update flag. The flag is atomic and coalesces mutation bursts; it is only set when accessibility is active.

## Verification

Release-build unit test:

```text
cargo test -p servo --test accessibility \
  test_accessibility_link_href_mutation_updates_click_action --release -- --nocapture
```

Result: passed. The first accessibility tree showed the anchor as `GenericContainer`; after `setAttribute('href', '#target')`, a new tree update exposed it as:

```text
Link (html_tag: "a")
label: "Example link"
```

The test also asserts that the node supports `Action::Click`.

## Remaining gaps

- Text input serialization remains incomplete: input types, dynamic values, checked state, labels, disabled/required/readonly state, and actions need a design that accounts for layout-safe DOM access.
- Paragraph/static text navigation remains architecturally incomplete. Raw `TextRun` nodes are filtered by AccessKit consumers, while `Paragraph` does not support text ranges; exposing paragraph text as a value would not solve mixed or interactive content.
- This increment does not attempt native macOS notifications or shell integration.
