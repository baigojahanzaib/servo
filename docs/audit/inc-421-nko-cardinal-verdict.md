# Increment 421: NKo cardinal counter-style verdict

`nko-cardinal` should not yet be implemented by copying the published Ready-made Counter Styles
entry. The entry is not part of the CSS Counter Styles predefined-rule list, Chromium recognizes
neither it nor `nko-ordinal`, and the standards questions remain open in
[w3c/csswg-drafts#8988](https://github.com/w3c/csswg-drafts/issues/8988).

The ordering is especially unsafe to copy mechanically: the published escape sequence is one through
zero, while the csswg discussion describes the straightforward numeric form as zero through nine.
N'Ko digits also run right-to-left, so visual ordering examples do not directly establish logical
string order. A hyphen-plus-space suffix is attested, but suffix choice alone does not resolve digit
ordering or bidi behavior.

Decision: treat `nko-cardinal` as standards-blocked rather than implementing a possibly incorrect
positional decimal style. If the csswg issue resolves the logical digit order and expected bidi
behavior, implementation can reuse the NKo digit table added for `nko-ordinal` and should validate
multi-digit values, zero, negative values, and marker suffixes against browser or specification
evidence.
