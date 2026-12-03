# Increment 263: document title as root web-area name

## Root cause

Feather/Chrome structural comparison showed that Chrome names the macOS `AXWebArea` from the document title (`Accessibility fixture`), while Servo exposed an empty title. Other control names largely matched. VoiceOver uses the web-area name when describing entry into web content, so this omission makes captions less useful even when descendant roles are correct.

The first implementation attempt reached the accessibility node correctly but was then overwritten because `<body>` was still treated as eligible for name-from-contents propagation. When the subtree changed, the generic subtree-name recomputation cleared or replaced the document-title label. Treating `<body>` as using host metadata rather than descendant text preserves the root web-area name.

## Implementation

Expose the first normalized document `<title>` text through the layout-safe DOM snapshot and use it as the `<body>`/root-web-area fallback accessible name when no explicit ARIA name is present. `<body>` is classified with the other elements whose names come from host metadata/attributes, preventing descendant text from overwriting the title.

`Document::title_changed` now marks the body/root web area as accessibility-damaged and requests a rendering update. This is a small document-metadata dependency path; it does not need to propagate through labels or ID-reference dependents.

Regression coverage asserts both the initial title and a `document.title` mutation in Servo's accessibility tests.

## Verification

Release Feather verification on macOS:

```text
file:///private/tmp/a11y-fixture.html
role=AXWebArea title=Accessibility fixture children=8
```

Dynamic title verification with a fixture that mutates after load:

```text
initial: role=AXWebArea title=Original dynamic title
updated: role=AXWebArea title=Updated dynamic title
```

Thus the AccessKit/macOS adapter path carries both the initial document title and later document-title invalidation to the native `AXWebArea` title.
