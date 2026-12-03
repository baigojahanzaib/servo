# Increment 252: accessibility slider adjustment

## Starting symptom

The macOS accessibility fixture exposes the ARIA slider as an `AXSlider` with value `40`, but no `AXIncrement`/`AXDecrement` action:

```text
slider: role=AXSlider ... value=40 ... actions=
slider_increment=unavailable
```

## Browser baseline

Chrome exposes both actions for the same fixture. Because the fixture is a custom ARIA slider with no key handler, performing them returns success without changing `aria-valuenow`. With a handler installed, Chrome's `AXIncrement` dispatches horizontal `ArrowRight` key input and `AXDecrement` dispatches `ArrowLeft`; for `aria-orientation="vertical"` they dispatch `ArrowUp` and `ArrowDown`. Both keydown and keyup listeners observe the sequence.

This confirms the mechanism-level semantics: platform numeric adjustment on author-managed ARIA ranges must be expressed as arrow-key input so page code owns the state mutation. The engine must not guess at or directly write `aria-valuenow` for arbitrary custom widgets.

## Implementation

Two pieces are required:

1. Layout must advertise `Action::Increment`/`Action::Decrement` for enabled sliders/spinbuttons even when no native numeric step exists. ARIA custom sliders normally have no HTML input step, and the missing step was why no actions were exposed.
2. Script must keep the existing native-input `stepUp`/`stepDown` path for HTML inputs, but for non-input slider/spinbutton targets dispatch trusted ArrowRight/ArrowLeft (horizontal) or ArrowUp/ArrowDown (vertical) keydown+keyup events at the target.

Release verification must use a handler-bearing slider fixture, since the original no-handler fixture correctly does not mutate in Chrome either.

## Release verification

Exact Feather release-build validation now matches the Chrome baseline. On a horizontal handler-bearing fixture, the actions are exposed and dispatch the correct horizontal keys:

```text
before value=40 actions=AXIncrement,AXDecrement
perform_error=0
after value=41
before value=41 actions=AXIncrement,AXDecrement
perform_error=0
after value=39
```

On an `aria-orientation="vertical"` fixture, the actions dispatch vertical keys:

```text
before value=40 actions=AXIncrement,AXDecrement
perform_error=0
after value=91
before value=91 actions=AXIncrement,AXDecrement
perform_error=0
after value=9
```

The native `<input type="range">` path still uses HTML stepping correctly:

```text
before value=40 actions=AXIncrement,AXDecrement
perform_error=0
after value=41
before value=41 actions=AXIncrement,AXDecrement
perform_error=0
after value=40
```
