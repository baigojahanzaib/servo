# Audit increment 45 — fetch(e.request) panic: the missing-signal invariant

## The defect

Discovered while verifying the passthrough pattern (`respondWith(fetch(e.request))` —
THE dominant real-world service worker shape) after inc-44 landed. Symptom sequence:
the worker's fetch handler entered, then died silently mid-expression — no JS
exception, no catch firing — and the page fell back to network. Launch log:

```
panicked at components/script/dom/fetch/request.rs:777:14:
    Should always be initialized in constructor and clone
thread: SW:localhost:8899/swpromise.js
```

## Root cause

`Request::Signal()` expects the signal field non-null "in constructor and clone" —
an invariant that holds only for Request objects created through the spec
constructor (step 30 sets it) or `Clone()` (step 5 sets it). Internal construction
through `Request::new`/`from_net_request` — which the service worker fetch-event
dispatch uses to build the event's request — bypasses both, leaving signal=null.
The moment worker code does anything that reads the input request's signal
(and `fetch(request)` does, at constructor step 6.3), the script thread panics —
a crash-class defect killing the worker silently.

Because the mediator channel dropped with the dead worker, the net layer's recv()
errored into the network fallback — masking the crash as "passthrough works but
worker logging vanishes". Lesson: silent worker-thread death is nearly invisible
in end-to-end behavior when network fallback is the failure mode.

## The fix (mechanism-level, at the chokepoint)

`Request::new` now initializes a default dependent abort signal (empty sources —
never aborts) on every constructed object. The spec constructor and `Clone()`
overwrite it with the correct dependent signal exactly as before; internal
construction paths now satisfy the invariant by construction instead of by luck.

## Verification

Same passthrough harness that produced the panic: worker does
`respondWith(fetch(e.request))` plus step-by-step beacon instrumentation
(pt-handler-entered / pt-fetch-accepted / pt-respondwith-called / inner resolution).
Pre-fix: only pt-handler-entered arrived, then thread death. Post-fix VERIFIED:
the full chain arrived — `pt-handler-entered → pt-fetch-accepted →
pt-respondwith-called → pt-inner-resolved status=200` plus
`PASSTHROUGH-GOT [PASSTHROUGH-REAL-CONTENT]` (network content served THROUGH the
worker) and the string-URL control `sf-handler-entered → sf-respondwith-called →
STRINGFETCH-GOT` — zero panics in the launch log. `respondWith(fetch(e.request))`,
the dominant real-world service worker pattern, now works end-to-end. Beacon
ordering in the log is network racing, not sequencing.

## Note on scope

This is not SW-specific: any internal Request construction that escapes the spec
constructor had the same latent panic (e.g. a worker doing `request.clone()` on a
fetch-event request would hit it at Clone's own signal read). The chokepoint fix
closes the class.
