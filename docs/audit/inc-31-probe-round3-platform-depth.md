# Increment 31 — probe round 3: platform depth verified substantially beyond estimates

20 more APIs empirically probe-tested (promise/roundtrip harness, not presence-checks):

**Verified WORKING**:
- dedicated workers full roundtrip (postMessage ping-pong)
- BroadcastChannel cross-context messaging
- MutationObserver + ResizeObserver firing correctly
- IntersectionObserver precise ratio (1.0 at full visibility)
- **SharedArrayBuffer constructs + WebAssembly shared memory produces a true shared buffer — wasm threads substrate present** (significant: required for ffmpeg.wasm/photoshop-class apps)
- OffscreenCanvas 2d context
- CompressionStream + TextDecoderStream
- AbortSignal.timeout
- error.stack populated, structuredClone handles Date/Map/regex rich types
- microtask ordering correct (micro before promise then timeout)
- crypto.subtle digest roundtrip
- selection API, geolocation interface, permissions-geolocation integration (state=prompt — the permissions wiring is real)

**Absent (correctly niche)**: IdleDetector, EyeDropper — both niche-class, no daily-driver impact.

**Audit-table impact**: upgrades workers/broadcastchannel/observers/streams/wasm-threads to verified-IMPLEMENTED. The modern-app-platform surface is substantially more complete than interface-counting suggested — the genuine gaps remain concentrated in media pipeline (WebCodecs/EME/MSE-seek), transport (WebRTC), and device access (USB/HID/serial).
