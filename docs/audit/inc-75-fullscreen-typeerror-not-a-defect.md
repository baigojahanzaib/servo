# Audit increment 75 — fullscreen TypeError rejection is SPEC-CORRECT, not a defect (correction to inc-74)

Linux lane, 2026-12-02. Source-level dig into the fullscreen TypeError suspicion catalogued in inc-74.

## Verdict: NOT A DEFECT — inc-74's suspicion was mistaken

inc-74 catalogued: "`requestFullscreen` rejects with TypeError — TypeError is itself suspicious, spec rejections should be InvalidStateError/NotAllowedError-shaped, suggesting a type-level failure path."

Direct read of `components/script/dom/element/element.rs` `RequestFullscreen` against the fullscreen spec shows the implementation follows the spec **verbatim**, and the spec itself mandates TypeError:

- **Spec step 3** (dom-element-requestfullscreen): "If pendingDoc is not fully active, then **reject promise with a TypeError** exception and return promise." — implemented exactly (`element.rs` step-3 comment + `Error::Type`).
- **Spec step 10.2**: "Reject promise with a **TypeError** exception and terminate these steps." — implemented exactly (step-10.2 comment + `Error::Type`).

The fullscreen spec genuinely uses TypeError for all its rejection paths — unlike e.g. the pointer-lock or wake-lock specs, it does not use InvalidStateError/NotAllowedError. inc-74's expectation of those error types was incorrect; there is no type-level failure path.

## What the probe actually observed

The inc-74 probe called `requestFullscreen()` without a user gesture. Step 5 of the spec algorithm requires "this's relevant global object has transient activation" — absent in a scripted probe — so `error` is set true and the promise rejects with the spec-mandated TypeError. This is the **correct spec behavior**, and matches what servo#368 verified end-to-end: rejection without gesture, resolve+exit with a real click.

## Corrections applied

- inc-74's fullscreen "defect" entry: REVERSED — behavior is spec-correct in both the rejection type and the gesture gating.
- The fullscreen audit verdict stands at IMPLEMENTED (servo#368) with no residual items.

## Symptom index update

- symptom: fullscreen button does nothing → NOT a defect if no user gesture preceded the call; TypeError rejection is spec-mandated. If rejection occurs WITH a real click, then dig — but servo#368 verified the click path resolves correctly.
