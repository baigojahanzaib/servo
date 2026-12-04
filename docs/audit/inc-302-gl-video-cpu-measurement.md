# inc-302 — GL video path removes most software-render playback CPU

## Evidence

After Feather PR <https://github.com/baigojahanzaib/feather/pull/819>, the
Linux X11 media handoff reaches `gl-zero-copy`. A 10-second thread-CPU sample
during YouTube playback on the exact fixed build measured:

```text
total 30.4
```

For comparison, inc-300's pre-fix CPU-fallback playback sample measured:

```text
total 157.5
```

The largest reduction is in llvmpipe rasterization threads: approximately
2.1–2.4% CPU per thread after the fix versus approximately 17.1–17.8% per
thread before it. `gstglcontext` appears at 1.6%, showing that the GL video
path is active rather than merely absent.

## Interpretation

On the software-rendered Linux VM, the EGL-display fix removed most of the
playback CPU previously attributed to video frame extraction/upload. This is
strong mechanism-level evidence that the render-path correction matters, but
it is not proof that real-hardware YouTube lag is fixed: the VM still uses
llvmpipe and cannot measure hardware compositing behavior.

## Hardware verification request

Windows/real-hardware verification should compare matched playback scenes and
record:

- `[video] render path` at startup;
- process CPU during steady playback;
- selected codec/resolution;
- visible frame cadence and hover responsiveness.

If hardware still lags while `gl-zero-copy` is active, the next dig should be
GLPlayer/WebRender texture upload and present cadence, not GStreamer CPU frame
extraction.
