# inc-96: macOS accessibility actions — link/button activation

## Verdict

**Mechanism-level fix verified locally.** Two independent pieces were missing before a VoiceOver/System Events press could activate web content on macOS:

1. Servoshell received AccessKit `ActionRequested` events for grafted web-content trees but dropped every non-root-tree request instead of forwarding it to Servo.
2. Servo's document accessibility tree did not declare `Action::Click` for clickable HTML elements, so macOS did not expose `AXPress` on web links at all. `<button>` elements were also serialized as generic containers rather than native buttons.

The fix declares click support for links with `href` and buttons, maps `<button>` to `Role::Button`, derives button names from contents, and forwards non-root AccessKit action requests from servoshell into Servo.

## macOS end-to-end evidence

Fixture: `a11y.html` with a heading, button, input, link to `a11y-target.html`, and paragraph. The test used System Events against a release servoshell built on macOS.

Before activation no web content was inspectable because AccessKit is lazy. After a direct-child query activated accessibility, the fixed tree exposed web content including:

- `AXButton` named `Press me` with action `AXPress`;
- `AXLink` named `Example link` with action `AXPress`.

System Events then performed `AXPress` on `Example link`. The shell URL field changed from:

- `http://127.0.0.1:8917/a11y.html`

to:

- `http://127.0.0.1:8917/a11y-target.html`

This proves the complete platform path: macOS action → accesskit_macos → egui/winit event → servoshell forwarding → constellation/script click → navigation.

## Automated coverage

`components/servo/tests/accessibility.rs` now checks that a link with `href` and a `<button>` expose `Role::Link` / `Role::Button`, content-derived labels, and `Action::Click` in the document accessibility tree.

## Remaining gaps

- `<input>` still serializes as generic structure rather than a text-input role with value/editing actions.
- Paragraph text is present as `TextRun` children but is not yet exposed as readable static text by the macOS `entire contents` query.
- Only click activation is wired here. Focus, value, selection, scroll, and other AccessKit actions still need role-specific support.
- VoiceOver itself could not be started on this VM, so verification used System Events, which exercises the same macOS accessibility API surface.
