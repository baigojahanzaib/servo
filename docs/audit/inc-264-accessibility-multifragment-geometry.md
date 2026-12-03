# Increment 264: accessibility multi-fragment character geometry

## Problem

Servo exposed optional AccessKit character positions and widths only when a text node was represented by exactly one horizontal left-to-right fragment. Ordinary inline text is split into multiple fragments at line-break opportunities, so phrase text and user-agent input text did not expose character geometry in the real browser tree. The macOS adapter could therefore answer string/range APIs but still returned zero `AXBoundsForRange` rectangles.

## Implementation

`process_text_character_geometry_request` now aggregates all nonempty fragments for a text node when they:

- cover the rendered text contiguously and completely;
- are horizontal left-to-right and use one glyph per Unicode scalar value;
- overlap vertically as parts of one unwrapped line.

Each fragment contributes glyph advances relative to the union of same-line fragment bounds. Geometry is still omitted for complex shaping, bidirectional or vertical text, incomplete coverage, and wrapped lines rather than exposing misleading positions.

The accessibility integration test fixture now uses `abcd efgh`, so it covers text split at a line-break opportunity rather than only a single uninterrupted word.

## Release verification

Exact Feather release binary using this Servo checkout, packaged in the macOS test bundle.

Simple spaced text (`abcd accessibility test page`):

```text
chars=28 visible=0+28
rangeForIndex1=1+1 styleRange1=0+28
string0+5=abcd 
bounds0+5=x=164 y=280.583333 w=42.233334 h=19
```

Original accessibility fixture static text (`Welcome to the accessibility test page.`):

```text
chars=39 visible=0+39
rangeForIndex1=1+1 styleRange1=0+39
string0+5=Welco
bounds0+5=x=172 y=360.966667 w=45.266666 h=19
```

Original fixture input (`Initial text`):

```text
chars=12 visible=0+12
rangeForIndex1=1+1 styleRange1=0+12
string0+5=Initi
bounds0+5=x=434.416667 y=397.733333 w=20.75 h=13
```

Chrome on the same fixture reports static `string0+5=Welco`, static bounds width `40`, input `string0+5=Initi`, and input bounds width `22`. Coordinates differ because the browser windows are at different positions, but Feather now exposes the same nonzero range-geometry shape. Feather's static `AXNumberOfCharacters` and `AXVisibleCharacterRange` are more complete than Chrome's static values (`39`/`0+39` versus `0`/`0+0` in this probe).

Status: multi-fragment single-line geometry implemented and release-verified; complex shaping and multi-line geometry remain intentionally unsupported.
