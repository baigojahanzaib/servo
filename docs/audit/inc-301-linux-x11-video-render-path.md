# inc-301 — Linux X11 video render path forced CPU fallback

## Evidence

Feather's Linux media setup passed an EGL context to Servo but paired it with
the raw X11 display:

```rust
MediaGlContext::Egl(...)
MediaNativeDisplay::X11(...)
```

Servo's `RenderUnix` accepts EGL contexts only with EGL or Wayland displays.
The mismatched pair made renderer construction fail, so the process logged
`cpu-fallback` even though `glsinkbin` was installed.

Surfman source shows why the pairing was wrong: its X11 backend is still
EGL-over-X11. `surfman::x11::connection::NativeConnection` contains both
`egl_display` and `x11_display`, and the context handle is EGL. The correct
handoff is therefore the X11 backend's `egl_display`, not its raw X11 display.

## Fix

Feather PR <https://github.com/baigojahanzaib/feather/pull/819> changes the
Linux X11 branch to pass:

```rust
MediaNativeDisplay::Egl(connection.native_connection().egl_display as usize)
```

## Validation

Exact-commit release validation on Xvfb, YouTube watch page, 45 seconds:

```text
[video] render path: gl-zero-copy | glsinkbin: true | d3d11decode: false | videotoolbox: false
```

Playback advanced through approximately 44 seconds of media samples. The log
had zero matches for matroska corruption, GStreamer criticals, or panics.

## Scope and remaining hardware question

This is a real Linux render-path correctness fix: before it, X11 sessions were
forced onto CPU frame extraction despite an available GL pipeline. It does not
by itself prove the reported real-hardware YouTube lag is fixed. The next
hardware verification should compare:

- whether the startup line reports `gl-zero-copy`;
- selected video resolution/codec;
- paint/render thread CPU and present cadence;
- whether playback remains smooth at the same resolution as the pre-fix build.

If `gl-zero-copy` is active but hardware playback remains laggy, the next
mechanism dig moves downstream into GLPlayer/WebRender texture upload/present
cost rather than GStreamer CPU frame extraction.
