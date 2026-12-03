# inc-240 — insertText WPT metadata correction after inc-238

## Verification method

The editing WPT wrapper `editing/run/inserttext.html` was copied temporarily to
an instrumented local probe that logged `add_result_callback` records to the
console. The probe was served from `tests/wpt/tests` so the real upstream test
data, selection markup parser, assertions, and innerHTML normalization were
used. The temporary probe file was removed after measurement; only the metadata
result is committed.

The target range was run against the release shell after inc-238/inc-239:

```text
editing/run/inserttext-probe.html?2300-2800
501 subtest results, no panic
```

## Measured passes

These `compare innerHTML` subtests now report `status=0` (PASS):

```text
foo<b>[bar</b>baz]
foo<i>[bar</i>baz]
foo<s>[bar</s>baz]
foo<sub>[bar</sub>baz]
foo<sup>[bar</sup>baz]
foo<u>[bar</u>baz]
foo<font face=sans-serif>[bar</font>baz]
foo<font size=4>[bar</font>baz]
foo<font color=#0000FF>[bar</font>baz]
foo<span style=background-color:#00FFFF>[bar</span>baz]
```

This confirms that inc-238 fixed a broad formatting-preservation class rather
than only the narrow plain-replacement fixture. Their stale `expected: FAIL`
entries are removed.

## Intentional negative control

The link case remains a real failure and its expectation is retained:

```text
foo<a href=http://www.google.com>[bar</a>baz]
expected "fooa"
actual   "foo<a href=\"http://www.google.com\">a</a>"
```

Thus Servo still incorrectly preserves a link when the selection crosses out of
the link, while preserving the other simple inline formatting contexts
correctly. Nested formatting, whitespace, and boundary cases still have many
orthogonal expected failures; this increment updates only subtests measured
directly with the real WPT harness logic.
