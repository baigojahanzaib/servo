# Increment 194 — subscript and superscript accessibility offsets

Static text now maps computed CSS `vertical-align: sub` and `vertical-align: super` (through the
`baseline-shift` longhand) into AccessKit `VerticalOffset`. Length/percentage baseline shifts do not
map to the binary AccessKit property and remain omitted. Dynamic vertical-align mutations update the
serialized text metadata.

Verification:

- `test_accessibility_text_vertical_offset`: PASS
- `test_accessibility_font_attributes`: PASS
