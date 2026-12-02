# Increment 213 — beforeinput verified: full InputEvent sequence editor-grade

## Empirical (display :0, xdotool real-key input, debug build)
`beforeinput:insertText data:"q" cancelable=true` fires BEFORE `input:insertText`
— correct ordering, correct inputType, correct data payload, correctly cancelable.

This is the surface rich-text editors (ProseMirror/TipTap/Google-Docs-class)
intercept to implement their own document models: beforeinput cancellation is
the entire editing primitive. Combined with inc-205's keydown/input fidelity the
editor-input surface is verified whole for plain-text input paths. (Composition/
IME paths remain unverified — no IME harness exists, and feather's own comments
note IME is unimplemented shell-side.)
