# Increment 360: root web-area focus expectation

## Finding

`test_accessibility_focus_moves` still expected initial focus to be the DOM `<html>` node. That expectation predates the fork's intentional root-web-area focus behavior. Servo now exposes the root web area as the default accessibility focus when no element has explicit focus, matching the embedder-facing web-area semantics needed by platform accessibility clients.

The observed `body` node in the failing assertion was not an incorrectly focused body element. It is the accessibility node with `Role::RootWebArea`; its `html_tag` metadata is `body` because that is the DOM element represented by the web-area node.

## Change

The focus test now asserts `Role::RootWebArea` directly for initial focus and for focus returning after same-document fragment navigation. This checks the intended accessibility semantics rather than the incidental DOM tag of the node representing the web area.

## Validation

On the Linux development VM, `test_accessibility_focus_moves` passed individually in about 0.23 seconds. No native macOS validation is claimed.
