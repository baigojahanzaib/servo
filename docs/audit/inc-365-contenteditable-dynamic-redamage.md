# Increment 365 — dynamic contenteditable redamage

## Finding

Text accessibility roles depend on ancestor editability: editable light-DOM text must be a
`TextRun`, while ordinary meaningful static text remains `Label`. Changing an element's
`contenteditable` attribute therefore changes the accessibility role of existing text throughout
its subtree, even when those text nodes themselves did not mutate.

The existing contenteditable attribute mutation path already dirties layout throughout the
subtree because caret placeholder boxes depend on editability. Layout damage alone is not enough
for accessibility serialization: text nodes with only `AccessibilityDamage::Layout` intentionally
skip DOM-property recomputation because they have no children and layout damage is primarily a
bounds/geometry signal. Without explicit node damage, a dynamic host can become editable while its
existing text descendants remain stale static `Label` nodes.

## Mechanism

When the `contenteditable` attribute mutates, add explicit accessibility `Node` damage for the
element's subtree in addition to the existing layout dirtying. This causes the host role and every
descendant text role to be recalculated through the normal accessibility damage path; no per-node
special cases are needed.

## Validation boundary

A Linux runtime accessibility test mutates an ordinary div into a contenteditable host and verifies
that the host becomes a multiline text input and its existing text descendant becomes a `TextRun`.
Compile validation passes. This is not native macOS VoiceOver validation.
