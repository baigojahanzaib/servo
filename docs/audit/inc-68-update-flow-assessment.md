# Inc 68 — SW update-registration flow: assessment (low practical value, optional)

## State
`ServiceWorkerRegistration.update()` and `onupdatefound` are commented out in the webidl; the `installing`/`waiting`/`active` slots exist and `set_installing` is implemented. Byte-comparison update detection does not exist anywhere in the registration path.

## Key mitigation discovered — practical impact is minimal
Feather's restored-registration path re-fetches and re-runs the worker script on every browser start (the re-register job boots whatever the script currently IS — verified in inc-56/57 verification runs). Unlike real browsers, which cache the script and only byte-check on `update()`/24h/navigation heuristics, **feather always converges to the latest script within one browser restart**. The spec's update machinery exists to solve staleness; feather has the opposite bias (always-fresh). What is genuinely missing:
1. `update()` API — sites calling `registration.update()` get a TypeError; rare but present in production PWA update-prompt patterns ("new version available" UX depends on it).
2. `onupdatefound` + installing/waiting visibility — the same update-prompt UX pattern. Without these a PWA cannot implement the standard "refresh to update" toast.
3. Byte-comparison semantics — installing a new worker ONLY when the script changed. Currently a re-register restarts the worker unconditionally, which is heavier than spec but not incorrect in outcome.

## Verdict
Lane-scale implementation (~half-day: webidl uncomment, registration update job, byte-compare against persisted script copy, updatefound event). Value: enables the standard PWA update-prompt UX pattern — real but narrow. Prioritize AFTER clients API if the SW arc resumes; both are behind real-PWA smoke testing in value.

## SW arc final state (all gaps now assessed)
- clients API: architectural, multi-session (inc-61)
- update flow: lane-scale, narrow value (this file)
- offline cold start: architectural upstream-shaped (inc-58)
- everything else: implemented + verified (inc-41..57, capstone inc-53)
