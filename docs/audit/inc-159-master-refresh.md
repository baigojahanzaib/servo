# Audit increment 159 — master table refresh + CSSOM drop-not-crash refinement

## New empirical finding this increment

Following up inc-158's parse-level probe with the exact crash path the census
described (CSSOM `cssRules` iteration over sheets containing
`@counter-style`/`@font-palette-values`): **no crash** — but the at-rules are
**silently dropped from CSSOM entirely** (`cssRules.length` 1 vs Chrome's 3;
only the plain style rule appears). So the crash-class claim is refuted on
the exact path it described, and the true state is spec-noncompliant silent
absence: pages iterating `cssRules` won't crash but also won't see counter
styles — feature detection via CSSOM is impossible, though the engine may
still apply the rules at paint time (unverified). Impact: negligible for
daily-driver use; documented for accuracy.

## Rows folded into the master table

- SharedWorker: PARTIAL-broken — roundtrip never completes (inc-157)
- WebAssembly: IMPLEMENTED-verified — 13/13 canonical detectors at parity (inc-156)
- wasm SIMD/threads/exceptions census row: verified-parity (inc-156)
- Notifications: requestPermission never settles (inc-157)
- popover: IMPLEMENTED-verified (inc-155)
- contenteditable/execCommand: verified-core at Chrome parity (inc-154)
- counter-style/font-palette: crash claim corrected to silent-CSSOM-absence (inc-158/159)
- SW activation census row: stale "stalls in installing forever" superseded — activation completes, ready resolves, capstone passes (inc-152, servo#530)
