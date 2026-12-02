# Increment 108: accessibility static text

## Finding

`accesskit_consumer` excludes raw `TextRun` nodes from the platform-facing tree. That is correct only when a parent text container supports text ranges. Servo emitted every DOM text node as `TextRun`, while `Paragraph` does not support text ranges (`supports_text_ranges` is limited to text inputs, `Label`, `Document`, and `Terminal`), so ordinary paragraph text was present in the internal tree but filtered out before macOS assistive technology.

AccessKit's own consumer fixtures represent static paragraph text as `Role::Label` children with the text in `value`; on macOS `Role::Label` maps to `AXStaticText`.

## Implementation

DOM text nodes inside user-agent widget shadow trees remain `TextRun` nodes for text controls. Ordinary DOM text nodes are now exposed as `Role::Label`; the existing layout path already serializes their rendered text into `value`.

## Verification

Release build, Apple Software Renderer:

```text
test_accessibility_static_text_is_exposed: passed
```

The test verifies that paragraph text is exposed as a `Label` with the expected value and that `accesskit_consumer::common_filter` includes it.

## Remaining gaps

- Static text lacks character positions/lengths and text-range navigation.
- Paragraph semantics remain grouped above static-text children rather than exposed as a native paragraph role on macOS.
- Text control internal runs still lack full editing/selection range metadata.
