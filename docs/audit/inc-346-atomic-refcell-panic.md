# inc-346 — atomic_refcell double-borrow panic on github-class content (feather-main builds)

2026-12-08, Windows dig lane.

## Fact

The fb1076 binary (feather **main** shell + dig-branch servo + the 4 servo#1076 paint
cherry-picks) cannot survive github-class content: it dies within 0.3–10s with a
reproducible Rust panic, captured by feather's own crash handler
(target/release/logs/crash-*.log, 4 instances on 2026-12-08 03:26–03:40 UTC):

```
panicked at atomic_refcell-0.1.14/src/lib.rs:132:23: already mutably borrowed
panicked at atomic_refcell-0.1.14/src/lib.rs:158:23: (borrow_mut conflict variant)
```

Both line numbers are the borrow-conflict panics of AtomicRefCell — line 132 is the
immutable borrow failing because a mutable borrow is held; line 158 is the mutable
borrow failing. This is a reentrancy or concurrency conflict on some AtomicRefCell
in servo's style/layout/paint machinery — memory-safe but process-fatal.

The panic produces a CLEAN rc=0 exit (crash handler captures then exits) with zero
stdout/stderr output — it is invisible in exit-code-based harnesses unless crash
logs are watched. Probes "surviving" as rc=0 at 1-10s are actually deaths.

## What it is NOT

- Not the heap corruption (0xc0000374). Different failure class entirely.
- Not present in the dig-branch binary (glvtest: dig feather shell + dig servo) —
  that combination corrupts on github but never panics this way.

## Attribution experiment in flight

Build (b): dig feather shell + dig servo + the 4 #1076 cherry-picks (= dig state
plus exactly the #1076 delta). If (b) panics on github → #1076's paint changes
induce the borrow conflict (plausible mechanism: the make_current-failure early
return now re-arms repaint synchronously; a repaint reentering display-list
construction while element-data borrows are held would panic exactly like this).
If (b) is clean → the trigger is feather-main shell behavior interacting with the
dig servo — in which case current fleet main may ship a browser that panics on
github-class content, a user-facing regression independent of #1076.

Either outcome blocks the #1076 corruption-incidence battery until resolved: any
after-binary that panics in seconds cannot measure corruption incidence (which
needs 8-13s+ of content exposure).

## Harness lessons banked

1. feather main does NOT support FEATHER_NO_FORWARD/FEATHER_NO_MULTIPROCESS — those
   are dig-branch-only diagnostics. Main always runs the single-instance handshake
   (`instance::primary_or_forward`). Probe harnesses must account for this.
2. Concurrent harnesses using `taskkill /IM feather-ui.exe /F` mutually murder each
   other's probes. erafire now uses PID-tree kills (`taskkill /PID <pid> /T /F`).
   Full serialization remains unimplemented — ignition and discrimination harnesses
   fundamentally conflict when concurrent.
3. Silent rc=0 fast exits = crash-handler-mediated deaths. When triaging probe
   behavior, check target/release/logs/crash-*.log before assuming a binary is
   "cleanly exiting".
