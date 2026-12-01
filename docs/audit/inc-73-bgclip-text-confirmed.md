# Audit increment 73 — bg-clip:text empirically confirmed broken (solid-block artifact), plus harness notes

Windows lane, 2026-12-02. Self-contained minimal repro + PrintWindow capture. Evidence: `inc73-bgclip.png`.

## Verdict

The audit's `bg-clip:text` PARTIAL row is confirmed exactly as catalogued, now with a minimal repro: text with `background-clip: text; color: transparent` over a gradient renders as a **solid gradient rectangle block** — the background paints across the full element box with zero glyph clipping, and the transparent text leaves the unclipped background fully visible. The control line (plain colored text, no clip) renders correctly, so this is specific to the glyph-clip path, not text rendering or gradients generally. Repro page: `work/idbtest/bgclip.html` (two divs, no external resources).

Impact framing per audit: instagram-tagline-class cosmetic artifact — sites using gradient headlines display a solid block instead of the headline text, which reads as a glaring visual bug to users even though it's "only" cosmetic. Repair is real rendering internals (glyph-mask clipping in the display-list/webrender path), not lane-scale; catalogued as a verified known-limitation.

## Harness notes banked this cycle

- vishot captures file:// URLs fine — self-contained repro pages are the cheapest visual verification shape (no network, no sidecar, 30s boot).
- Disk exhaustion is a live build hazard on this machine: stale worktree target dirs (5+GB each) accumulate silently. A cargo build failing with `os error 112` mid-script-bindings cost one full build cycle. Rule: delete `*/shell-new/target` in any worktree whose PR has merged; check `df -h /c` before firing builds.
