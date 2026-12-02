# Increment 186 — scroll-paint "defect" REFUTED same-day: Xvfb artifact; scroll-paint verified working on a real display

> **CORRECTION — same-day, before merge.** The defect this document describes
> does not exist on real hardware. The identical release binary, page, and
> programmatic scrollTo on the VM's real display (:0, 2560x1920) paints the
> scrolled-to content perfectly — heading and color blocks all render. The
> total paint failure reproduces only on the Xvfb harness display (:99).
> **Scroll-dependent verification MUST NOT use the Xvfb display** — scroll
> input reaches the engine (scrollY updates) but the composited output never
> reflects it there, producing exact mimicry of a raster-pipeline defect.
> Third instance of the probe-channel lesson: the display is part of the
> measurement system. What follows is the original artifact-side evidence
> chain, preserved because the harness lessons at the bottom are permanent.

## Finding — LATER REFUTED AS XVFB-ARTIFACT (see correction header)

On the release binary at feather-engine tip, scrolling — by ANY mechanism —
updates the page's scroll position but the newly-visible content never paints:
the initial viewport's raster is all that ever reaches the screen.

Probe matrix (Xvfb, release binary, zero input injection for the decisive rows):

| probe | result |
|---|---|
| programmatic `window.scrollTo(0, 2500)` | scroll executes (JS-verified), newly-visible blue box + heading never paint — zero target-colored pixels |
| DOM mutation AFTER the scroll (forces new frame) | frame regenerates but STILL lacks the scrolled content — the scroll offset never propagates into painted output even on fresh frames |
| dynamic DOM injection at initial viewport, no scroll | paints correctly (60000 lime pixels) — the composite channel itself works; frames reach screen when generated |
| xdotool wheel events | scrollY changes 0 → 1862 (events reach servo) — paint unchanged |

## What this means

Scrolling is broken in a way sweep testing never caught: every scoreboard
verdict is an initial-viewport read. Real-world severity depends on whether
the defect is environment-specific (Xvfb/llvmpipe software raster) or general —
the mac/windows lanes have not reported it, but their testing is also
initial-viewport-dominated. **Re-verification on real hardware is the first
follow-up** — if general, this is the single most user-critical defect open:
feather cannot browse below the fold of anything.

## Mechanism hypotheses (unverified, in priority order)

1. **Script-scroll never generates a new display-list frame with updated
   scroll offset.** In webrender-driven compositing, scroll offsets ride on
   display-list spatial nodes / property bindings. Input-wheel scrolls may go
   through a compositor fast path, but script-driven scrollTo only repaints if
   layout produces a new frame — evidence (mutation-after-scroll still blank)
   suggests even regenerated frames carry the stale/zero scroll offset, which
   points deeper: the compositor's scroll state and layout's scroll state may
   be disconnected entirely in this embedding.
2. Tile/viewport raster invalidation missing for regions outside the initial
   raster — but this predicts partial painting, not total absence.
3. Feather-side: paint() composites the correct frame but egui re-uses a
   cached texture — refuted-ish by the dynamic-injection success (same channel
   updates fine when content changes at zero scroll).

## Harness lessons folded in

- xdotool `End`/`Page_Down` key injection does NOT scroll pages in this
  harness (scrollY stays 0 — measured). xdotool wheel clicks DO scroll
  (scrollY 0 → 1862). For scroll probes use programmatic scrollTo + scrollY
  title reporting — fully input-free.
- IMPLICATION FOR CLUELY: the below-fold blankness was measured on Xvfb with scroll-dependent methods — it may not exist at all on real hardware. Re-verification of cluely on :0 is a cheap open item; inc-185's raster-layer conclusion is downgraded to unverified.
- inc-185's cluely read ("content moved visually after End") is now suspect —
  the End key never scrolled; what moved was ambiguous. The DOM-census
  evidence stands (content present + styled visible); the paint failure is
  better explained by THIS increment's general scroll-paint defect than by
  anything cluely-specific. Cluely is very likely just a victim of the general
  defect, not a site-specific bug.

## Frame-generation discrimination (FEATHER_DIAG, zero-rebuild harness)

Scroll moved to t=12s inside a 10-20s diag window: frames collapse from 132
(load window) to 2 — but nonzero. A frame DOES generate after the scroll (the
scroll itself or its title update), yet the screen never shows scrolled
content. **Frame starvation is refuted: frames generate and composite (the
dynamic-injection probe proves the channel), but their content does not
reflect the scroll position.** The defect is in servo's scroll-state →
composited-frame propagation, not in feather's paint scheduling. This is
engine-deep — compositing/raster layer — and sized architectural unless the
propagation break is a single missing message.

## Dig entry points

- servo compositor scroll propagation: how InputEvent::Wheel vs script scroll
  update the painted frame — components/compositing scroll state, and whether
  webview.paint() receives/uses layout scroll offsets.
- DONE: frame-generation discrimination above — frames fire, content wrong.
- Next: trace how webview.paint() obtains scroll offsets — whether the
  compositor's scroll state (input-driven) and layout's scroll state
  (script-driven) are unified at all in this embedding. Suspect the answer is
  no: input-wheel and script-scroll may write to disconnected state.
