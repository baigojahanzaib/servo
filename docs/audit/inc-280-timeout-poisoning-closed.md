# Timeout-poisoning regression — closed, not reproducible on current tip

## The original report

Flagged ~8 days prior: on the then-current engine, once one page timed out,
every subsequent page failed to load until the browser process restarted.
Stock Servo recovered fine. Coordinator instruction: verify on current main
(much changed since — memory-purge chain, compositor arc, editing arc).

## Test method (windows lane, current tip 2aef25094cb, shipprobe binary)

Guaranteed-timeout page: local hang server on 127.0.0.1:8899 — accepts the
connection, reads the request, never responds. Server-side connection logging
gives ground truth that the load was genuinely attempted and genuinely hung.

Two navigation patterns tested, since the original report did not pin which:

**New-tab pattern** (single-instance forwarding): boot on example.com, forward
hang URL (opens as new tab), wait 75s, then forward normal pages. Results —
post-hang example.com 405, wikipedia 125, bbc 275: all full renders.

**Same-tab pattern** (FEATHER_EVAL bridge evaluating
`window.location.href = ...` in the active webview — true same-tab navigation,
the crawler's pattern): boot on example.com (sig 405), navigate to the hang
page. Server log confirms `GET / HTTP/1.1` received at nav time; the load hung
for 75s with the old document still displayed (correct spec behavior — a
pending navigation does not commit until first response bytes). Then same-tab
navigations: example.com 405, bbc.com/news 278 (visually verified: full masthead,
nav, live photos painting), ebay 310. Every subsequent page loads normally.

## Verdict

**Does not reproduce.** Both navigation patterns survive a genuinely-hung
never-completing page load followed by load-cancellation (the act of navigating
away aborts the pending load — the real-world analog of a harness timeout).
No process restart needed; zero degradation in subsequent loads.

## Why it likely fixed itself

Not pinned to a single commit — the defect predates the entire compositor
transformation arc (#679+), the memory-pressure/purge chain (inc-235/236),
the arena purge (#680), and the pipeline-quiescence work (#665/#666), any of
which plausibly touched the stuck-pipeline state machine. Given the original
report lacked a repro rig, closing as fixed-by-drift rather than excavating
the exact repair commit — the negative is the deliverable.

## Repro rig (banked for any future recurrence)

- `work/hangserver.py` — never-responds server with connection logging
- `work/sametabtest2.py` — same-tab eval-bridge navigation sequence
- `work/timeouttest.py` — new-tab forwarding variant
