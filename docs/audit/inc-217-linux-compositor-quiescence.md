# Audit increment 217 — compositor quiescence failure on inert real pages (linux lane)

## Finding (P0-adjacent, budget-relevant)

After the shell idle-spin fix (feather#752 — verified: about:blank and
example.com both settle to 0.0% CPU), real pages still burn heavily when fully
settled: wikipedia 97%, github 164%, amazon 203% (multi-core). The burn is
servo producing continuous compositor frames on pages with ZERO observable
activity — measured 36fps frames, 1345 newframes in 20s, on a page where
probe-injected MutationObserver counted ZERO mutations in 2s, getAnimations()
is empty, no videos, no iframes, no animated images (all SVG/static PNG).

## Elimination evidence (all measured idle at ~0% CPU)

- static PNG image — innocent
- SVG-in-img — innocent
- webfont (@font-face) — innocent
- inert 20Hz setInterval doing layout reads — innocent (0.3%)
- hidden-DOM-mutation interval at 20Hz — innocent (0.7%)

So the engine quiesces correctly through timers, hidden mutations, images,
fonts — yet NOT on real pages. Something else in real-page content or behavior
drives continuous frame production.

## Cost structure evidence

perf during the burn: dominated by llvmpipe JIT threads (software GL
rasterization) — the continuous frames are each fully re-rasterized. Two
separable issues:
- (A) the frame production itself — engine defect, hardware-independent
- (B) per-frame cost amplified by software rasterization — environmental on
  GPU-less machines; on real GPU hardware the same defect costs much less
  CPU but is still nonzero (compositing + upload + the engine-side frame work)

## Hypotheses ranked for the next dig

1. **paint-composite feedback loop**: each present/composite generates a
   follow-up compositor frame (the main.rs comments already document fear of
   this self-sustaining pattern). Discriminator: does frame rate scale with
   present rate, and do frames stop if the shell stops consuming?
2. A content feature present on all three real pages but not probe pages:
   position:fixed/sticky elements, box-shadows, border-radius compositing,
   form controls, scrollbars-as-content.
3. Servo-internal timer-driven invalidation (e.g. image cache maintenance,
   font shaping cache, something polling at frame rate).

## Discrimination path

Bisect with real-content probes: position:fixed probe, form controls probe,
shadows/gradients probe — each cheap (the measure harness is 15s per probe).
Or jump straight to engine instrumentation: log WHY each compositor frame is
produced (the invalidation reason) — components/compositing knows.
