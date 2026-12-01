# Audit increment 44 — respondWith byte-fidelity bodies (BodyType::Bytes)

## The gap being closed

inc-43's first-cut respondWith consumption used `BodyType::Text`: the body bytes were
UTF-8-decoded into a JS string and re-encoded with `.into_bytes()`. Any binary content
(images, wasm, compressed assets, non-UTF8 text) served by a service worker was mangled
— invalid UTF-8 sequences replaced with U+FFFD — making interception useless for
real PWAs, whose entire point is serving binary assets from cache.

## The upgrade

One-line consumption change plus a new extraction path in the body handler:

- `consume_body(cx, &*response, BodyType::Bytes)` — resolves the body promise with a
  `Uint8Array` object instead of a string (servo's `run_bytes_data_algorithm` builds
  the typed array via `create_buffer_source::<Uint8>` — a faithful byte copy).
- `RespondWithBodyHandler` now extracts with
  `TypedArray::<ArrayBufferViewU8, *mut JSObject>::from(obj)` + `to_vec()` — the same
  typed-array copy path used by WebRTC data channels and DOMMatrix, which respects
  view offset/length and yields exact bytes.

Deviation note: any non-object resolution (shouldn't happen for BodyType::Bytes) falls
back to an empty body rather than failing the interception — containment over strictness.

## Verification harness

`/tmp/restylebench/swbytest.html` + `swbytes.js`: worker responds to `bin.dat` with a
12-byte Uint8Array containing invalid-UTF-8 sequences (`[0,1,2,255,254,128,10,200,159,66,0,13]`
— bytes that CANNOT survive a UTF-8 decode/re-encode roundtrip). Page reads the
response as arrayBuffer and beacons `BYTES-EXACT-MATCH` or `BYTES-MISMATCH` with the
received prefix. Under the old Text path this harness must produce BYTES-MISMATCH;
under the Bytes path it must produce BYTES-EXACT-MATCH. The harness is a discriminator
by construction.

## Status — VERIFIED

Live run on the discrimination harness produced the exact sequence
`bytetest-loaded → sw-bytes-responded → BYTES-EXACT-MATCH`: all 12 bytes including
the invalid-UTF-8 sequences survived worker → respondWith → extraction → mediator →
net response → page arrayBuffer. (`bin.dat` does not exist on the test server, so a
network fallback could only have produced MISMATCH — the match is conclusive proof
the bytes came through the SW path intact.) Binary-body interception is now
byte-exact: images, wasm, compressed assets served from service workers work.

Bonus verification folded in: worker-originated fetches already carry
`service_workers_mode = None` per the spec step in script's fetch() (fetch.rs:394),
so the dominant real-world passthrough pattern `respondWith(fetch(request))` cannot
recurse — no re-interception loop is possible by construction.
