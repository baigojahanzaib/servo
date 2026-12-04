# inc-351: accessibility static text ranges

Status: fixed and validated end-to-end on Linux AT-SPI.

## Concrete defect

Linux AT-SPI probes expose ordinary static text objects with correct names and
bounds, but without a usable Text interface. For example, broad-fixture output
such as `/home/ubuntu/wltest/inc347-atspi.txt` has entries like
`label 'Current link'` with no `textlen` or text content. Chrome exposes the
corresponding static text objects with both role `static` and Text interface
contents (`textlen=12 text='Current link'` in
`/home/ubuntu/wltest/a11ywide-chrome.txt`).

Servo exposes ordinary web text as AccessKit `Role::Label` leaf nodes with the
text stored in the node value plus character segmentation/geometry. The vendored
consumer already treats those labels as text-run-like when containers assemble
ranges over them, but `NodeRef::text_runs()` only searched filtered children.
A leaf label therefore had no text runs under itself, so
`supports_text_ranges()` was always false for the static text object itself and
the AT-SPI adapter withheld the Text interface.

## Fix

Include the node itself in `text_runs()` when it is text-run-like. Containers
continue to collect descendant text runs exactly as before; the only behavior
change is that a leaf text label can expose a range over its own value. This is
the minimal mechanism fix for static text objects and does not change editable
text-input behavior.

Regression coverage: `leaf_label_supports_text_ranges` verifies that a value-
backed leaf label supports text ranges and round-trips its full text.

End-to-end validation: `/home/ubuntu/wltest/inc351-atspi.txt` shows static text
children exposing Text-interface contents across headings, links, buttons, form
labels, details text, list items, and dialog text; for example
`textlen=10 text='Wide probe'` and `textlen=12 text='Current link'`.
