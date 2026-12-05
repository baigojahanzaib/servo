# Increment 430: `@counter-style speak-as` architectural verdict

## Finding

`speak-as` is parsed by the vendored counter-style model (`auto`, `bullets`, `numbers`, `words`,
and named counter styles), but nothing consumes it. This is not a small omission in counter text
generation: the descriptor controls how a speech synthesizer should announce a counter, not the
counter's visual representation.

Chromium headless CDP accessibility probes did not expose any observable text/name/value difference
for otherwise-identical counter styles using `speak-as: bullets`, `numbers`, `words`, or `auto`.
That is expected: browser accessibility trees generally expose the rendered marker text, while the
speech interpretation is assistive-technology output behavior rather than replacement text.

## Architectural constraint

AccessKit 0.25 has no generic speech-pronunciation or counter-announcement metadata. It has text
labels/values and Braille-specific alternatives (`braillelabel` / `brailleroledescription`), but no
portable property into which Servo could serialize `speak-as` semantics. The macOS adapter likewise
cannot implement a correct cross-platform mechanism by changing the exposed marker text: doing so
would falsify the visible content for screen readers, braille output, selection, and text search.

Implementing `speak-as` therefore requires a deliberate accessibility-protocol design first:

1. define representation-independent speech metadata in AccessKit or an equivalent internal
   abstraction;
2. map it correctly on each platform adapter or establish that the platform has no equivalent;
3. only then thread counter-style `speak-as` through layout/generated-content serialization.

Until that protocol exists, the correct behavior is to expose the visual counter representation
unchanged. Treating this as a missing string rewrite would be a mechanism-level regression.

## Validation state

Architectural verdict only. Chromium CDP evidence was used to confirm that standard accessibility
tree text does not encode the tested `speak-as` distinctions. No runtime behavior changed.
