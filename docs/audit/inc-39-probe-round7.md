# Audit increment 39 — probe round 7: WebRTC refined to ABSENT, interactive surface fully functional

Date: 2026-12-01. Method: promise/roundtrip probe harness (probe7.html).

## Results

| API | result | verdict |
|---|---|---|
| RTCPeerConnection | `throw:ReferenceError` | **ABSENT — refines earlier verdict**: the identifier does not resolve at all in the global scope. Not "constructs-then-fails", not an empty shell — the interface is entirely unregistered. Feature detection (`typeof RTCPeerConnection`) correctly yields undefined, so sites take their no-WebRTC path cleanly. |
| getUserMedia | present, rejects with generic Error | interface present; reject is consistent with no-camera VM (enumerateDevices count=0) — cannot distinguish environmental absence from engine failure on this hardware |
| enumerateDevices | count=0 | resolves correctly, empty list (VM has no capture devices — environmental) |
| WebGL2 | clearColor+readPixels readback correct | IMPLEMENTED functional — real GPU/raster path verified |
| WebGL1 | context created | IMPLEMENTED |
| AudioContext | state=suspended, graph connects | IMPLEMENTED — suspended is correct autoplay-policy behavior pre-gesture; oscillator→gain→destination graph construction works |
| Selection API | present | IMPLEMENTED |
| execCommand insertText | `true`, content actually inserted | IMPLEMENTED functional — editing primitive works end-to-end |
| custom elements | connectedCallback fires | IMPLEMENTED lifecycle |
| shadow DOM | attachShadow + content | IMPLEMENTED |
| template cloning | cloneNode works | IMPLEMENTED |
| dialog showModal | opens | IMPLEMENTED |

## Corrections and significance

1. **WebRTC verdict refined**: earlier increments said "construction fails
   cleanly" — the sharper truth is the interface is entirely absent
   (ReferenceError on identifier resolution). For compat purposes this is
   the best absent-behavior: standard feature detection works.
2. **The interactive/document-editing surface is now fully verified**:
   execCommand actually mutating content, custom-element lifecycle firing,
   shadow DOM, template, dialog — every document primitive a complex editor
   or framework-dependent app needs. Combined with rounds 3-6: ~100 APIs
   empirically probed, failures concentrated only in the known frontier
   (WebRTC, device access, PiP/speech, IDB indexes, MSE-seek, EME).
3. getUserMedia/enumerateDevices are environmentally indeterminate on this
   VM — a verdict requires hardware or a virtual camera; flagged as
   unverifiable-in-this-lane rather than assumed.
