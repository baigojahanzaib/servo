# inc-94: macOS frame cadence on Apple Software Renderer — 12-15fps, environment-bound

## Verdict

Current `feather-engine` release servoshell sustains only **12-15fps rAF cadence** on this macOS VM in both headed and headless modes. This is much worse than the Linux software-rendering measurement (~48fps), but it is not yet evidence of a macOS product regression: the VM exposes **Apple Software Renderer** rather than hardware GL/Metal, so the measurement is an environment floor, not a real-Mac performance verdict.

## Harness and results

Harness: `docs/audit/perf-harness/framebench.html`, release servoshell at `100fae8e3`, `--window-size=800x600`, local server. Two headed runs and one headless run:

| run | compositor-transform | layout-driven |
|---|---|---|
| headed 1 | 12.1fps, median 82.3ms, p90 85.1ms | 12.1fps, median 82.9ms, p90 88.8ms |
| headed 2 | 12.3fps, median 81.6ms, p90 88.4ms | 14.7fps, median 68.1ms, p90 83.7ms |
| headless | 12.8fps, median 78.2ms, p90 89.8ms | 13.4fps, median 74.9ms, p90 83.2ms |

Renderer in all runs: `Apple Software Renderer`, GL `4.1 APPLE-23.1.1`.

## Interpretation

- Headed and headless cadences are the same, so window presentation / egui chrome compositing is not the dominant cause.
- Compositor-transform and layout-driven batteries are again similar, matching the Linux finding that the limiter is flat pipeline cost rather than workload-specific layout cost.
- The flat cost is much larger here (~70-83ms/frame vs Linux ~20.6ms/frame). Prime suspect is the Apple Software Renderer GL path in the VM, not macOS windowing.
- Hardware-GPU verification remains open and is required before quoting a user-visible macOS frame-rate number. This VM also cannot verify accelerated zero-copy media for the same reason.

## Follow-up

Run the same harness on a Mac with hardware GL (`ANGLE Metal` / Apple GPU class) before prioritizing any frame-scheduler or present-path fix. If hardware still misses 60fps, profile the paint/composite pipeline; if hardware reaches 60fps, record Apple Software Renderer as a VM-only limitation.
