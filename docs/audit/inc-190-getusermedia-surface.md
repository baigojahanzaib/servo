# Increment 190 — getUserMedia/MediaDevices surface verification

## Probe results (release binary, hardware-less VM)

| surface | result |
|---|---|
| `navigator.mediaDevices` | EXISTS |
| `getUserMedia` | function present |
| `enumerateDevices` | function present, promise RESOLVES with correct empty list (0 devices on this VM) |
| `getUserMedia({video:true})` | promise REJECTS — error `.name` is plain `Error`, not a spec DOMException name |

## Spec deviation: rejection error shape

Spec: rejection must be a DOMException with a meaningful name —
`NotFoundError` (no device satisfies constraints), `NotAllowedError`
(permission denied), `NotReadableError` (hardware in use), `OverconstrainedError`.
Observed: generic `Error`. Sites that branch on `err.name` (all real capture
UX does — "no camera" vs "you denied permission" are different UI) cannot
distinguish failure causes. Moderate impact; graceful either way since the
promise does reject rather than hang.

## Open discrepancy (unexplained — flag for dig)

Source read of `components/script/dom/media/mediadevices.rs` GetUserMedia on
feather-engine shows an implementation that NEVER rejects: it resolves with a
stream that simply has zero tracks when input streams can't be created (the
expected path on hardware-less/null-backend systems). Yet the probe observes
a rejection. Two candidate explanations, undiscriminated:
1. ServoMedia backend in feather builds errors in a path that rejects
   upstream of the DOM layer
2. feather shell's anti-fingerprinting shim (engine.rs:1377) — but that shim
   is gated on `!navigator.mediaDevices`, which is false when servo's
   implementation exists, so it should not apply. If it DOES apply, the shim
   gating is broken — that would be a feather-side bug worth fixing because
   the shim's error shape is the non-spec one observed.

DISCRIMINATED same-day: `getUserMedia.toString()` returns JS source —
**the feather shim applies despite the `!navigator.mediaDevices` gate**.
Root cause candidates: shim executes before servo's lazy binding materializes,
or the gate evaluates in a context where the binding isn't visible. Either way:

1. The observed rejection shape is FEATHER-side, not servo — the shim's
   `new Error('NotFoundError: ...')` produces `.name === "Error"` because the
   spec name is in the message string, not the error object.
2. Servo's real implementation is being MASKED — and it is ALSO spec-violating
   in the opposite direction: resolves with a zero-track stream when no device
   exists (spec requires rejection with NotFoundError).

Correct fix is servo-side: reject with a properly-named DOMException when
constraints request tracks but none could be created. The feather shim should
then be removed for mediaDevices since the engine provides the surface.

## Also noted

- enumerateDevices returns no labels/kinds detail on empty — correct for
  zero-device systems; per-spec, kinds require permission in most engines anyway.
- No permission prompt integration exists for capture — the prompt infra
  (inc-157 era, notifications/geolocation) doesn't cover media capture yet.
