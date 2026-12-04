# inc-299 — heap-corruption repro matrix: concurrency-dependent race characterized

## Status: OPEN — corruption requires media construction CONCURRENT with heavy page load

Follows inc-298. Systematic reproduction matrix (8-round cold-boot batteries, 30-55s windows):

| scenario | deaths | media activity |
|---|---|---|
| github homepage, full media | ~30% (consistent across eras) | 2 MSE players spawn |
| github, all media dlls removed | 0/16 | none |
| github, decode dlls removed | 3/8 (baseline) | construction only, no data flow |
| github, FEATHER_NO_GLVIDEO=1 | 3/8 (baseline) | full minus GL sink |
| github + heap verification (IFEO 0x70) | **0/14** | full — corruption SUPPRESSED |
| single progressive mp4, active playback | 0/8 | full decode+render |
| two progressive mp4s | 0/8 | full |
| MSE webm single player, full servomse data flow | 0/8 | servomse CREATE/push/samples |
| MSE construction/teardown churn loop | 0/6 | repeated pipeline create/destroy |
| youtube.com homepage | 0/6 (null — media never engages) | none |

## Key inferences

1. **No isolated media configuration corrupts** — not MSE data flow, not construction churn,
   not decode, not GL sink. Every isolated media exercise is clean.
2. **Corruption requires the conjunction**: media pipeline construction (even aborted/
   decodeless) happening CONCURRENTLY with github-scale page load (massive CSS parse,
   huge DOM, heavy allocation churn).
3. **Heap-layout/timing-sensitive**: standard heap verification (tail/free/validate padding)
   suppresses it completely (0/14 vs ~30% baseline, p<1%). Either a race window closed by
   allocation serialization, or a small linear overflow absorbed by verification slack.
4. Victim memory is in the Windows system heap (C-side: gst/glib/ANGLE), detection-phase
   deterministic (307/516/834/1284 line counts), corruption itself earlier.
5. Full pageheap capture impossible — memory exhaustion kills the browser at 78 lines
   (no exception, silent abort).

## Interpretation fork for next cycle

A. **Race in glib object lifecycle** — teardown racing heavy-load activity; verification
   serializes allocations and closes the window.
B. **Small linear overflow in a C allocation** — verification tail padding absorbs it.
   If (B), the corrupting write is small (bytes) and adjacent-block-directed; size-class
   analysis of victim blocks may identify the object type.

## Recommended next instruments

- Amplified repro: heavy-DOM/synthetic-parse page + embedded MSE video — bridge the gap
  between clean isolated tests and github-scale reproduction for fast iteration.
- Capture-side: victim heap-block analysis — the crashing thread's corrupted heap segment
  contents are partially recoverable from fuller dumps; object vtable/signature recognition
  could identify what was corrupted.
- Audit target remains: servomse/glib object lifecycle at pipeline teardown under
  concurrency — specifically anything dropping glib objects on gst streaming threads
  during error-teardown.
