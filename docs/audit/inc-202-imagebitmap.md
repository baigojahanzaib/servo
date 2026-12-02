# Increment 202 — ImageBitmap/createImageBitmap verified functional; ImageCapture confirmed absent

## Probe results (release, title-channel)

- `ImageBitmap` + `createImageBitmap` both present
- `createImageBitmap(canvas)` resolves with correct-width bitmap — the decode
  path works for canvas sources
- invalid input rejects with proper DOMException name (`InvalidStateError`) —
  error paths correctly shaped
- `ImageCapture` undefined — confirms the audit's ABSENT note (camera-dependent
  anyway; same hardware-blocked class as getUserMedia)

## Table update

ImageBitmap: present-and-functional verified. ImageCapture: absent confirmed.
Camera-capture-dependent surfaces (ImageCapture, getUserMedia real capture)
all sit behind the same constraint: no capture hardware on lane VMs + the
gstreamer webrtc backend panic documented in feather engine.rs:966.
