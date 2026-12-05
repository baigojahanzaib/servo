# Increment 390 — empty inline editing-host focus outline verdict

## Question

The empty-inline visual-caret regression test disables `outline` because a zero-width focused
inline editing host otherwise paints a small solid focus outline over the caret. This needed a
mechanism verdict: was Servo incorrectly showing that outline, or incorrectly painting it above
the caret?

## Evidence

- WPT `css/selectors/focus-visible-script-focus-001.html` and `focus-visible-017.html` expect
  initial programmatic focus, before any user interaction, to match `:focus-visible`. Servo's
  focus handler therefore intentionally starts in the keyboard-input modality.
- Since contenteditable editing hosts support keyboard input, they match `:focus-visible` when
  focused. The resulting default `outline: auto` is expected behavior, not a contenteditable
  caret bug.
- A Linux Chromium headless probe with an explicit `outline: 3px solid black` on a zero-width
  empty inline editing host painted 176 black outline pixels and only 1 blue caret pixel. The
  outline therefore covers the caret in Chromium as well; this is normal CSS painting order, not
  a Servo paint-order defect.
- The same Chromium probe without an explicit outline did not match `:focus-visible` for initial
  programmatic focus in this Chromium build, diverging from the WPT expectation above. That does
  not make Servo's WPT-aligned behavior wrong.

## Verdict

No rendering fix is warranted. The visual-caret test correctly uses `outline:none` to isolate
caret painting from the legitimate focus ring. Authors can likewise suppress or restyle outlines
when their design requires it, subject to normal accessibility guidance. This closes the open
question left by inc-389.
