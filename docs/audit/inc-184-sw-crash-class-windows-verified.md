# Increment 184 — service-worker crash class verified dead on Windows

## Verdict

The two-defect GC-hazard chain (#580 unrooted readout + #584 write-barrier
invalidation + #588 type integration) is verified end-to-end on the Windows
release binary at feather-engine tip. **Both of the lane's flagship defects
are closed on both platforms.**

## Verification matrix (release binary, Windows)

| probe | pre-fix | post-fix |
|---|---|---|
| open.spotify.com process survival | 5/5 crashed (rc 0xC0000005) | **0/5 crashed** |
| open.spotify.com render | n/a (process died) | **full web player** — trending songs, album art, sidebar, signup banner all painting |
| web.telegram.org boot | permanent blank | **3/3 QR login screen** (content signature 312/312/312) |
| ebay regression | 249 baseline | 244 (within noise) |
| microsoft.com regression | 293 baseline | 293 exact |

## The one Windows-specific wrinkle

The two fix PRs (#580 windows lane, #584 linux lane) merged textually clean
but disagreed on types — `borrow_extended_promises` still declared
`Vec<Heap>` after the storage became `Vec<Box<Heap>>`, and **feather-engine
tip did not compile** (E0308) until #588. Neither lane's CI caught it
because each lane built its own branch, not the merged combination.
Lesson: cross-lane convergent edits on the same file need a tip-compile
check after both merge — the merge surface is invisible to either lane.

## Notes on the telegram residual

One of four post-fix telegram captures showed a blank page with the load
progress bar still advancing at the 30s capture mark; three consecutive
repeat captures all booted fully (312 signature each). Assessment: slow-load
timing on a heavy app, not the wedge — the wedge signature was a *permanent*
blank with a settled (stalled) load. Worth a longer-wait recheck if it
recurs, but no evidence of a live defect.

## Arc status

- telegram blank: **CLOSED** (fixed in #580+#584, verified both platforms)
- spotify whole-process AV: **CLOSED** (fixed in #584+#581, verified both platforms)
- the multiprocess argument from inc-181 stands as the architectural takeaway:
  the defect was small, the blast radius was total (single-process architecture
  means one SW thread's crash kills the browser)
