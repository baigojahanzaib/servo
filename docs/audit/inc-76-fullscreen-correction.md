# Audit increment 76 — correction: fullscreen TypeError is spec-correct transient-activation rejection, not a defect

Windows lane, 2026-12-02. Correction to inc-74's fullscreen framing after source inspection.

## The correction

inc-74 read `requestFullscreen()` rejecting with TypeError as "suspicious — suggesting a type-level failure path rather than a policy rejection." Source inspection (`components/script/dom/element/element.rs` `RequestFullscreen`) shows the opposite: **the rejection is exactly what the fullscreen spec mandates** for invocations that fail the readiness/support/activation checks, and our probe necessarily fails one of them — the spec requires *transient activation* (a real user gesture), which a devtools-eval-driven probe can never have. Servo correctly tracks transient activation and correctly reports its absence: that is a positive verification of the activation machinery, not a negative result for fullscreen.

## What this means for the audit row

- The fullscreen API surface is present, the permission/policy plumbing runs, and transient-activation gating works per spec.
- The actual **transition** (element going fullscreen after a real user click) remains unverified — verification requires real input injection, which is environmentally blocked on this machine (locked console session; synthetic JS events do not create transient activation by design). This is a harness limitation, not evidence of breakage.
- Revised status: surface verified, transition unknown-but-untestable-here. Downgrade from "catalogued defect" to "unverified transition"; youtube-fullscreen-button user impact unknown either way.

## Symptom index

- symptom: `requestFullscreen()` rejects with TypeError in a devtools-driven probe → expected per spec (no transient activation in eval context); NOT evidence of a fullscreen defect. Verify with real user input before digging engine code.

## Meta-lesson for the audit

Eval-driven probes can verify *negative-requirement* machinery (rejection paths, activation gating, permission prompts) but never positive gesture-gated behavior. Rows depending on user gestures must be marked harness-limited rather than defect-suspect when a gesture-shaped rejection is observed.
