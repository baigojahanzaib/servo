# inc-506 — structuredclone "SM clone buffer key missing" root cause: cross-process delivery of SameProcess-scope clone streams

Measurement piece responding to ux-sweep defect routing (feather#967/#969).
Evidence-grade reproduction included.

## Verdict

The `SM clone buffer key missing` panic at structuredclone.rs is a
**multiprocess-only, cross-process delivery defect** in the SameProcess-scope
clone machinery introduced by the SAB unlock commits
(5f26d9f7abf, 2f1ca404cd0):

- `SameProcess`-scope writes park the SpiderMonkey-owned
  `JSAutoStructuredCloneBuffer` in a **process-global** registry and only a
  u64 key travels in `StructuredSerializedData`.
- The write scope is chosen **statically per call-site** — window.postMessage,
  dissimilar-origin window postMessage, service worker client postMessage,
  and MessagePort.postMessage all use `SameProcess` unconditionally — with no
  knowledge of which process the destination lives in.
- In multiprocess mode any of these messages crossing a content-process
  boundary arrives carrying a key that was parked in the *writer* process.
  The reader's registry is empty; `take_sm_buffer` panics.

## Reproduction (decisive)

Harness: page on `http://127.0.0.1:8901` embedding an iframe from
`http://127.0.0.2:8902` (distinct hosts → distinct content processes in mp),
posting 30 cross-origin `postMessage`s on iframe load.

```
SERVO_DEBUG_SC=1 servoshell --headless --multiprocess http://127.0.0.1:8901/a.html
```

Result: 30 `sc-park` events in the writer process, then
`SM clone buffer key missing — buffer already consumed or never parked`
on the receiver's Script thread — the exact ux-sweep signature.
Single-process control: 30 parks, 30 takes, zero misses, no panic.

## Reconciling the mp-on/off attribution (sweep-002 correction)

sweep-002's table shows structuredclone panics in exactly **one** cell:
stackoverflow mp-on (2 occurrences), and **zero in every mp-off cell**.
The "mode-independent" verdict covers the crash classes as a whole
(dominated by the webgl death spiral, since shown to be largely a
debug-build artifact); the structuredclone signature itself did not
reproduce in single-process in either sweep. Combined with the mechanism
above — cross-process delivery is impossible in sp — the honest reading is
that this defect is mp-only. No in-process variant need be postulated; the
sp "crashes reproduce" observation is other defect classes.

## Statically unsafe call sites

All use `SameProcess` unconditionally:

- `window.rs:2766` — Window.postMessage (cross-window)
- `dissimilaroriginwindow.rs:256` — cross-origin window postMessage
- `client.rs:98` / `serviceworker.rs:130` — service worker client messaging
- `messageport.rs:158` — MessagePort.postMessage (ports entangle cross-process)

Provably in-process and safe: workers (threads in the content process),
`structuredClone()` builtin, stream tee clone (immediate write+read).

## Fix design options

1. **Dual-write carry** (recommended): perform both serializations —
   SameProcess (parked key, zero-copy, SAB-correct in-process) and
   DifferentProcess (byte stream). Carry both; the reader uses the SM buffer
   on key hit, falls back to the byte stream on miss. Non-SAB messages are
   correct everywhere; SAB-bearing messages keep correct in-process sharing
   and degrade to DataClone cross-process (previously: panic). Cost: double
   serialization per postMessage — bounded, no constellation plumbing, no
   regression to the worker SAB unlock.
2. **Scope-by-destination**: correct-in-principle but requires the writer to
   know the destination's process — that knowledge lives in the
   constellation, not the script thread. Invasive plumbing.
3. **Graceful degradation only**: take-miss becomes DataClone instead of
   panic. Mitigation, not fix — loses all cross-process messages.
4. **Conservative re-scoping**: revert cross-process-capable APIs to
   DifferentProcess. Simple but regresses SAB sharing over in-process
   MessagePorts (real usage: worker-to-worker channels in modern players).

Recommendation: implement option 1; optionally land option 3 first as cheap
crash-hardening since it is independently correct (a missing key can never
be a correct read in any design).

## Secondary defect surfaced during the dig (not this PR)

sweep-002 amendment-2's `Unknown pipeline id for input event` — input
routing is never rebound to the replacement pipeline after crash recovery.
Small surface, high daily-driver value, separate dig.
