# Increment 212 — multiprocess RAM cost measured on release: +42MB first tab, ~+84MB per additional

## Measurement (release binary post-#745-wiring, trivial probe page, idle-ish)

| mode | browser process | content process | total |
|---|---|---|---|
| single-process | 267MB (one process) | — | **267MB** |
| multiprocess | 226MB | 84MB | **310MB** |

- First-tab cost: **+42MB (+16%)**
- Per-additional-tab cost ≈ the content process (~84MB release) — because event
  loops spawn unbounded per-pipeline processes with no pooling
  (constellation/event_loop.rs). Single-process mode shares one script+layout
  stack across tabs, so its per-tab marginal cost is far lower.
- The browser process itself shrinks (267→226) as script+layout move out — the
  overhead is duplicated per-process infrastructure: JS runtime, font/image
  caches, webrender state.

## Verdict for the default-on question

**Not viable as default-on against the <150MB-idle budget** without a process
pool: 3 tabs ≈ +250MB over single-process. The crash-containment value is real
and proven (SIGSEGV capstone passed in debug), so the mode stands as an opt-in
for crash-prone sessions (`FEATHER_MULTIPROCESS=1`). The mechanism-level path to
default-on is a bounded process pool (chrome-style site-isolation grouping),
which is an architectural item, not a lane increment.

## Notes
- Debug-mode ratios measured earlier (+101MB / +25%) overstate the release cost
  (+42MB / +16%) — release measurement is the valid one per measurement rules.
- The measurement binary must actually contain the wiring: strings-test
  FEATHER_MULTIPROCESS before trusting numbers — a stale feather checkout
  produced a wiring-less binary mid-dig here.
