# inc-236 — compositor transform animation performance and visual cadence

Status: measurement complete against merged inc-235 (`151e4abe36e`, servo#679). This is an honest performance/correctness tradeoff note, not a claim that script-side ticking has been removed.

## Harness

Release Feather build on Xvfb `:99`, using the inc-235 infinite `translateX` fixture. CPU measurements read total process `utime+stime` over an 8s steady-state window after a 3s warmup. Visual cadence measurements recorded the X11 root at 60fps for 2.5s with ffmpeg and scanned the magenta animated box position in 150 frames.

## CPU results

| fixture / mode | feature off | feature on |
| --- | ---: | ---: |
| trivial page, normal display-list limiter | 1.083 CPU cores mean (1.042–1.136, 3 runs) | 1.241 cores mean (1.201–1.295, 3 runs) |
| 3000-static-row page, normal limiter | 1.096 cores mean (1.084–1.116, 3 runs) | 1.265 cores mean (1.179–1.357, 3 runs) |
| 3000-row page, instrumented single run | 1.010 cores, 249ms layoutphase total/10s | 1.181 cores, no continuous layoutphase window |
| trivial page, `FEATHER_DL_MIN_INTERVAL_MS=0` | 1.117 cores | 1.115 cores |

The important control is the last row: once the old path is allowed to update visuals every animation tick, CPU is identical within noise. The higher CPU in the normal configuration is therefore not evidence that dynamic properties are intrinsically more expensive; it is the cost of doing more visual work that the old path was suppressing.

## Visual cadence results

| mode | frames analyzed | frames with visible position change | distinct x positions | median positive delta |
| --- | ---: | ---: | ---: | ---: |
| feature off | 150 | 45 | 46 | 4px |
| feature on | 150 | 96 | 97 | 2px |

The animation moves at 80px/s. The feature-off median step of 4px corresponds to roughly 20 visual updates/s, matching the display-list churn limiter's 50ms interval. The feature-on median step of 2px corresponds to roughly 40 visual updates/s; exact cadence is somewhat undercounted because the scanner samples every second physical pixel and the software-rendered pipeline is already around 48fps rather than 60fps.

## Interpretation

1. inc-235 does eliminate continuous layout/display-list rebuilding for the narrow fixture. The 3000-row control produced 249ms of measured layoutphase work over 10s with the preference off and no continuous layoutphase window with it on.
2. The larger product-visible effect is smoothness: dynamic transform bindings bypass the display-list rate limiter, approximately doubling visual update cadence in this fixture.
3. That extra smoothness costs CPU on software rendering because more frames are actually composited. Normal-mode total CPU rose about 13–15% in these measurements, while the uncapped control shows parity. This is a tradeoff, not a free performance win.
4. Script-side animation sampling still runs every tick. This milestone reduces layout invalidation and display-list churn; it is not full compositor-owned Web Animations and does not remove the animation tick itself.
5. On GPU-backed systems the compositing cost of additional transform-only frames should be lower than on this software-rendered Xvfb environment. Hardware verification remains open.

## Follow-ups

- Measure on hardware GPU before deciding whether the CPU cost is product-significant.
- If software-rendered CPU becomes a complaint, consider an explicit adaptive frame budget for dynamic transform updates rather than accidentally relying on the display-list churn limiter.
- Measure a real complex page before attributing large layout savings; even the synthetic 3000-row page spent only ~25ms/s in layoutphase work in this simple shape.
