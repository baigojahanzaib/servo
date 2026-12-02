# Audit increment 218 — idle-burn root cause: rIC piggyback drives the full rendering pipeline (linux lane)

## Root cause (verified by probe reproduction)

`requestIdleCallback`'s v1 implementation kept the animation-frame pump alive
by registering an internal no-op rAF callback (`AnimationFrameCallback::IdleCallbackTick`)
whenever any idle callback was pending (document.rs `request_idle_callback`
and re-registered in `run_the_idle_callbacks`).

Chain: any pending rIC → `animation_callbacks_running` permanently true →
webview counts as animating → `AnimationRefreshDriverObserver` ticks the
constellation at full frame rate forever → every tick runs the complete
update-the-rendering pipeline: reflow, display-list rebuild+retransmit,
WebRender frame generation, rasterization, present.

Self-perpetuating rIC chains are not an edge case — they are the standard
deferred-work pattern of modern frameworks (analytics, hydration schedulers,
chunked task queues; YouTube's scheduler rides rIC, which is why the
starvation fix added this mechanism in the first place). Any page using the
pattern burned a full core at idle regardless of whether anything visually
changed.

## Evidence

- Probe reproduction: trivial page with `function f(){requestIdleCallback(f)};requestIdleCallback(f)`
  burns 100.3% CPU settled; a single rIC burns 0.0%. The mechanism is
  sufficient and necessary.
- reflowprof on wikipedia: 357 rendering-driven reflows per 10s (~36fps),
  paired 1:1 with layout-query reflows; restyle present on every pass.
- paint trace: 38 SendDisplayList + 38 GenerateFrame per second on a settled
  page with zero DOM mutations in a 2s MutationObserver window, zero
  animations (getAnimations empty), zero videos/canvas/SMIL.
- Eliminated as causes: static png, svg-in-img, webfonts, inert 20Hz timers,
  hidden-DOM-mutation timers, position:fixed, form controls,
  shadow/gradient/radius, finite CSS animations/transitions (all idle ~0%).
  Interrupted animations (element removed/hidden/canceled mid-flight) clean
  up correctly — not a stuck-animation-state bug.
- rust-lang.org and news.ycombinator.com quiesce perfectly (0.0%) — simple
  sites without continuous deferred-work scheduling. wikipedia/github/amazon
  burn 97-203%.
- Local wget copy of the same wikipedia article does NOT burn — the burn
  requires live JS execution, not the content/layout itself.

## Fix (this PR's companion commit)

1. Removed the pump-keeper rAF registration (both sites). rIC flushes are
   driven solely by the script thread's 16ms rendering-update timer — the
   frame-independent path the original starvation fix added as a fallback.
   `animation_callbacks_running` now reflects only genuine page rAF, so the
   compositor stops producing frames when nothing animates.
2. `Document::update_the_rendering` now skips the reflow + epoch bump +
   display-list regeneration entirely when nothing layout-affecting is
   pending (no restyle reason, no display-list dirty flag, no accessibility
   damage). Idle-callback ticks that leave the document untouched degenerate
   to cheap callback execution instead of a full pipeline rebuild. Any
   invalidation performed inside the callbacks sets the usual reasons and
   takes the full path unchanged.

## Why this preserves YouTube hydration

rIC callbacks still flush at the 16ms timer cadence — the same rate as
before — they just no longer drag the rendering pipeline with them.
Hydration work scheduling is unaffected; only the forced re-rendering stops.

## Verification (post-fix measurements)

Fixed vs unfixed, same pages:
- paint trace on the rIC-chain probe: SendDisplayList/GenerateFrame dropped
  from ~38/s to ~1/s — display-list regeneration on idle-callback ticks is dead
- script thread on wikipedia: idle-wait 96-97%, rendering-update bucket 3-4%
  (was ~continuous); Script#1 thread measures 2% CPU
- static controls unchanged: example.com/static probes still settle to 0.0%;
  genuinely-animating pages still animate (infinite-animation control unaffected
  in behavior, though see residuals)

## Residuals (documented, not fixed here)

1. **Invalidation-driven continuous rendering on heavy sites**: wikipedia's JS
   invalidates rendering every frame regardless — restyle=true on every pass
   with zero DOM mutations (IntersectionObserver churn detected:
   RenderingUpdateReason::IntersectionObserverStartedObservingTarget re-fires
   continuously; mediawiki-style deferred JS re-registers observers and probes
   layout every rIC flush, and the flush rate is still frame-cadenced when
   invalidation exists). Each invalidation produces a full display-list rebuild
   + retransmit + re-raster. On this GPU-less VM the raster cost dominates:
   llvmpipe threads burn ~80% CPU collectively on wikipedia. On GPU hardware
   the per-frame cost is far lower, but the frame production itself is still
   wrong when nothing visibly changes. The architectural fix is damage-driven
   rendering: restyle/layout passes that produce no visual change should not
   generate frames, and display lists byte-identical to the previous build
   should not be retransmitted or re-rasterized.
2. **rIC chain hot-drain**: a pure self-perpetuating rIC chain drains for the
   full 50ms spec deadline per flush (~1.4M callbacks/sec measured on a trivial
   probe). Chrome-class browsers also burn on endless rIC chains — the pattern
   is a busy loop by construction — but the flush cadence (16ms re-poke) could
   be relaxed toward the 50ms deadline granularity for additional headroom.
   Not done here: YouTube-hydration latency sensitivity needs measurement first.
3. The `AnimationFrameCallback::IdleCallbackTick` variant is now unused except
   for its no-op match arm; left in place to keep the enum stable for any
   in-flight branches.

## Diagnostics added

`FEATHER_RENDER_DEBUG=1` rate-limited eprintln of which rendering-update
reasons fire (`[renderwhy] ...`) in `Document::needs_rendering_update` —
same style as the existing `SERVO_SCRIPTPROF` instrumentation.
