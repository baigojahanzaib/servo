# Inc 65 — Fullscreen verified IMPLEMENTED + base-table staleness correction

## Fullscreen: IMPLEMENTED end-to-end (empirical)
Gesture-driven verification (xdotool click → requestFullscreen in click handler):
- Programmatic requestFullscreen without user gesture **rejects** with TypeError — spec-correct (transient activation required; servo's check at element.rs:4655 includes `has_transient_activation()`).
- With a real click: promise resolves, `document.fullscreenElement` populated with the target element.
- `document.exitFullscreen()` resolves, fullscreenElement returns to null.
- Embedder side: feather handles `NotifyFullscreenStateChanged` through PENDING_FULLSCREEN → winit borderless fullscreen (shell-new/src/main.rs).
The base-table row "youtube fullscreen button untested" is resolved: the machinery is fully implemented; remaining risk is site-integration only.

## Base-table staleness corrections (rows overtaken by the inc-41..64 arc)
The completeness-audit.md tables predate the SW/a11y arc and mislead prioritization. Corrected verdicts:
- **Service workers: was "PARTIAL P1"** — now substantively IMPLEMENTED for offline-first PWAs: registration + persistence across restarts, install/activate events spec-ordered with waitUntil gating, fetch interception with full request fidelity (method/headers/mode/destination/body), respondWith all forms byte-exact, CacheStorage complete (add/addAll/match/keys, relative keys, persistent across restarts). App-shell capstone passes with stock PWA code. Remaining gaps: clients API + update-registration flow (multi-session structural, inc-61), fully-offline cold start (architectural, inc-58).
- **CacheStorage: was "PARTIAL P1"** — resolved with the SW arc above.
- **Notifications** — delivery path verified in inc-45.
- **Autoplay policy: was "fails on github/twitch untriaged"** — exonerated (backlog item 5): the github hero residual closed visually after servo#309; autoplay mechanism itself verified working.
- **Accessibility** — not previously in the tables at all: engine pipeline verified live (accesskit with incremental damage); shell bridge implemented and verified end-to-end on Linux (feather#689): AT-SPI registration, correct web-content roles, frame-ordered graft activation.
- **mozjs stencil** — repaired and re-enabled (servo#319/#357).

## What legitimately remains PARTIAL/ABSENT (unchanged, implementation-scale)
- MSE large-leap seek (architectural — documented analysis)
- IDB durability/corruption edge cases + heavy-IDB site compat (notion-class untested)
- getUserMedia capture path (unverifiable on this lane — no hardware)
- AudioWorklet, ImageCapture, PaintWorklet (absent/stub upstream)
- bg-clip:text glyph-clip path (paint-level gap)
- CSS masking, multi-column layout (implementation absent behind pref flags)
- Shared workers, StorageManager accuracy (P2/P3)
