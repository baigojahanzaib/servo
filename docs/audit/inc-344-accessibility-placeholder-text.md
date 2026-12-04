# inc-344: accessibility placeholder text exposure

Status: fixed and end-to-end validated locally.

## End-to-end probe

Feather's Linux AT-SPI path can now be validated locally with:

1. `dbus-run-session`;
2. `org.a11y.Status IsEnabled=true` on `/org/a11y/bus`;
3. the release shell on Xvfb;
4. `/usr/bin/python3` plus `pyatspi` (`python3-pyatspi`).

Probe artifacts:

- fixture: `/home/ubuntu/wltest/a11yprobe.html`
- Feather tree: `/home/ubuntu/wltest/inc344-atspi-deep.txt`
- targeted interface probe: `/home/ubuntu/wltest/inc344-atspi-target.txt`
- Chromium comparison: `/home/ubuntu/wltest/inc344-atspi-chrome-target.txt`

The end-to-end result is much stronger than the old “coverage unknown” state:
the shell exposes controls and the web document exposes heading, landmark,
link, paragraph, button, label, input, checkbox, image, list, list-item, and
slider roles. The link exposes its resolved hyperlink URI and the slider
exposes a correct Value interface (`current=4`, `min=0`, `max=10`).

## Refuted activation hypothesis

`IsEnabled=true` before Feather launch still results in the application being
visible on the AT-SPI desktop. Therefore the suspected accesskit initial-state
activation miss is not the defect here; do not implement that fix without new
evidence.

## Concrete defect

Chromium exposes an empty `<input placeholder="Your name">` as:

- Text interface content: empty;
- attributes including `placeholder:Your name`.

Feather instead exposed the placeholder through the AT-SPI Text interface as
though it were editable content (`Your name`), while the placeholder attribute
was absent.

The mechanism is Servo's accessibility flat-tree construction. Text controls
intentionally preserve user-agent shadow contents so the real editable text run
and selection positions survive. However the shadow tree also contains a
separate `PseudoElement::Placeholder` container when a placeholder is shown.
That placeholder text run was included too. AccessKit's consumer only exposes a
text input's placeholder when the input has exactly one empty text run; the
extra non-empty placeholder run made the input look non-empty. As a result the
placeholder was both hidden as placeholder metadata and serialized as editable
text.

## Fix direction

Filter `PseudoElement::Placeholder` containers out of accessibility flat-tree
children. The real editor text run remains present, so an empty input still has
an empty editable run for caret/selection geometry. Non-empty inputs continue
to expose their actual value text. Placeholder metadata remains on the host
control through the existing `placeholder`/`aria-placeholder` property path.

## Validation

Exact-commit release validation against `/home/ubuntu/wltest/a11yprobe.html`:

- empty input: `/home/ubuntu/wltest/inc344-atspi-after2.txt` now exposes
  `placeholder-text:Your name`, Text length `0`, and empty Text content;
- non-empty control (`value="abc"`):
  `/home/ubuntu/wltest/inc344-atspi-value.txt` exposes Text length `3` and
  content `abc`;
- checkbox remains `checked`; slider remains `current=4`, `min=0`, `max=10`;
  button, editable-text, text, action, value, and component interfaces remain
  available where expected.

The targeted unit test compiles, but direct debug execution is blocked by a
pre-existing accessibility-test harness thread-state panic that also affects
`test_basic_accessibility_update`; it is therefore not evidence against this
patch. End-to-end AT-SPI release validation is the meaningful local evidence.

Regression coverage:
`test_accessibility_placeholder_is_not_editable_text_content` asserts that the
consumer exposes the placeholder as placeholder metadata, the input value is
empty, no text run contains the placeholder text, and the empty editor run is
still present.
