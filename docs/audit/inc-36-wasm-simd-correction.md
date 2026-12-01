# Audit increment 36 — CORRECTION: wasm SIMD is IMPLEMENTED, inc-35 verdict retracted

Date: 2026-12-01.

## Correction

inc-35 reported "wasm-simd ABSENT" based on `WebAssembly.validate` returning
false for a hand-crafted v128 module. **The probe bytes were malformed, not
the engine.** Cross-checking the same bytes against V8 (node) also failed
validation — the module encoding itself was wrong (section-length miscount),
so the false result proved nothing about servo.

Re-probed with correctly-encoded modules (generated programmatically with
section lengths computed, verified valid in V8 first):

- control (i32.const) module: validate=**true**
- v128 SIMD module (`v128.const` + function type returning v128):
  validate=**true**
- SIMD module instantiation: **ok**

**Verdict: wasm SIMD is IMPLEMENTED in servo feather-engine.** Retracts the
inc-35 absence verdict and its "cheap-win mozjs flag" speculation — there is
no gap and nothing to enable.

## Lesson for the probe method

Hand-crafted wasm binaries are unreliable probe inputs: a malformed probe
produces false absence verdicts indistinguishable from real ones. Rule going
forward for this audit: binary-format probes must be cross-validated against
a reference implementation (node/V8) before the engine result is trusted.
Text/interface-level probes (the majority of rounds 3-5) are unaffected.
