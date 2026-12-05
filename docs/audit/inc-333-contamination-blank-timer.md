# Audit increment 333 — noise-era contamination resolved, blank corruption, timer-resolution candidate

2026-12-05. Heap-corruption dig.

## The noise era was measurement cross-contamination

The 3.5-hour "noise era" (12:21-15:48 UTC) in which all browser processes died
silently at 1-5s with rc=1 is now attributed substantially to **overlapping
measurement harnesses**: multiple python battery scripts ran concurrently, and
each harness's `taskkill /IM` cleanup killed the other's rounds. git-bash `ps`
and `kill` are unreliable for Windows processes, so stray harnesses were
invisible and unkillable from the shell that started them. When the last
overlap was killed (`powershell Stop-Process`), rounds immediately survived —
noise "cleared" instantly after resisting hours of rest-based clearing attempts.

Consequences:
- All rate comparisons from noise-era batteries are void (they were already
  suspect from the serial-position confound).
- Exoneration verdicts stand: they rest on capture-verified corruption events
  with levers active, which contamination cannot fabricate.
- The "environmental degradation" analysis (pageheap/procdump/registry/event
  logs) was chasing an artifact.
- New measurement rules: single-harness-at-a-time enforced via powershell
  process enumeration; harness-kill race artifacts (DEAD@15s rc=1) treated as alive.

## Blank-page corruption — with a contamination caveat

A zero-script zero-network file:// page produced capture-verified corruption in
noise-era batteries (3 events). However, in overlap eras the capture file is
shared across concurrent instances: growth during a blank round could have come
from a concurrent github instance of the overlapping harness. The "blank
corrupts" verdict is therefore **provisional** pending clean-era replication.
If it replicates, corruption requires nothing beyond bare page embedding and
every content-driven theory is dead. Clean-era measurement is running.

## New prime candidate: timer resolution

`timeBeginPeriod(1)` in feather shell-new/src/main.rs raises the process timer
resolution to 1ms at startup. servoshell never raises timer resolution — it
runs at the Windows default ~15.6ms. Timer resolution shifts sleep granularity,
thread quantum behavior, and context-switch timing process-wide — exactly the
class of environmental difference that opens or closes race windows for a
timing-sensitive corruption race. It is a feather-only, never-before-levered
difference hiding in plain sight since the dig began. Lever `FEATHER_NO_TIMER1`
built, deployed, and under interleaved test.

## Second candidate: window transparency

Feather's window is created `.with_decorations(false).with_transparent(true)`;
servoshell's default on Windows is opaque and decorated. Transparent windows use
per-pixel-alpha layered composition — a different DWM surface path and a
different EGL/ANGLE pixel format. Lever `FEATHER_OPAQUE` already existed;
under interleaved test alongside the timer lever.

## Noise-death anatomy (in case any non-contamination residue exists)

Captured one noise-era death log: the blank page loads fully (loadstat
Complete), then the process exits rc=1 with no panic, no error, no exception,
no capture. A `Resuming an already resumed timer` warning appears mid-log.
On Windows servoshell installs no crash handler, so rc=1 is not crash-handler
output; most noise-era rc=1 deaths are now believed to be taskkill artifacts.
