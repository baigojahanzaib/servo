# Native experiment: progressive media buffering budget

The prior inc-321 audit (#770) identified a 500 MiB playbin/uridecodebin buffer ceiling. The current player still sets it unconditionally. This is a ceiling, not a measured allocation; the prior local progressive fixture occupied only 266,240 bytes in queue2. MSE uses separate bounded appsrc queues.

This patch adds an opt-in FEATHER_PROGRESSIVE_BUFFER_MIB (8–500 inclusive integer MiB, fallback 500) for Seekable streams only. The existing shipping default and other stream policies remain unchanged.

## Acceptance
1. Build release from this PR; run the progressive_buffer_experiment_tests unit tests on the native builder (select the GStreamer backend crate from its Cargo.toml). Verify a clean build and unchanged default playback.
2. Use identical real-hardware configurations, a local HTTP Range-capable source serving a large MP4/WebM, and a repeatable constrained-network fixture. Repeat each run with no variable, 128, 64 and 32 MiB. On Windows PowerShell, set `$env:FEATHER_PROGRESSIVE_BUFFER_MIB = "64"` before launching the patched browser; remove with `Remove-Item Env:FEATHER_PROGRESSIVE_BUFFER_MIB`. Restart between runs. Test 8 MiB only as a stress control, not a suggested shipping value.
3. Capture GStreamer DOT graphs and sample actual queue2 current-level-bytes, maximum bytes, process private/committed memory, physical footprint and GPU memory. Log startup time, seek latency, rebuffering, decoded frames, dropped frames, network bytes, and CPU. Compare one and multiple playing tabs. Use the same media bitrates, resolution, network profile and hardware acceleration.
4. Exercise pause/resume, fast and slow forward/backward seeking, repeated playback, background/foreground switch, audio-only, video-only, and audio/video synchronization. Include MSE/YouTube and live streams as negative controls; their buffer configuration must stay unchanged. Repeat on target hardware, not just llvmpipe.
5. Only propose a shipping cap if actual occupancy and memory improve without stalls, excessive refetch or degraded quality. No improvement is a valid result; do not lower the default on the basis of the configured ceiling.

Rust tests added, not executed in the authoring runtime. No native playback or RAM gain has been measured.