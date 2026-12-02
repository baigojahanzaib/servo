# Inc-228 — animated-image windowed upload implementation state

Implementation successor entry for inc-221/222. This file is deliberately banked
early as compaction-resistant state; validation results are appended when measured.

## Implemented shape

- Animated RGBA/BGRA images no longer upload the historical all-frames decoded
  buffer to WebRender. Uploads copy a deterministic 16-frame window containing
  the active frame (`ANIMATED_IMAGE_UPLOAD_WINDOW_FRAMES`).
- Descriptor offsets are rebased relative to the current upload window. Within a
  window the existing cheap `UpdateImageForAnimation` descriptor-only path is kept.
- Crossing a window boundary sends a data-bearing `UpdateImage` for the same key.
  The painter treats an existing animation-cache key as animated and replaces the
  cached Arc, so the prior window can drop.
- When the net-side full decode has already been evicted, window construction uses
  a streaming re-decode that walks the decoder but retains only the target window;
  earlier frame buffers are dropped one at a time rather than accumulated.
- Animated decoded bytes are now evictable. After windowed upload the net-side
  full decode is dropped immediately; visible animated images are exempt from the
  static-image geometry protection because their WebRender key now owns only the
  bounded window and must not be deleted by byte eviction.
- Static-image behavior is unchanged: static images still upload/share the full
  single-frame buffer and byte eviction still deletes/re-uploads their keys.

## Important invariants / traps

- Do not delete animated image keys during byte eviction. Unlike static images,
  their key no longer references the net-side full decode; deleting the key would
  break the animation without being necessary for memory reclaim.
- Window re-upload must use a copied `Vec`, not `GenericSharedMemory::from_arc_vec`
  of the full decode. Sharing the full Arc recreates the original bomb.
- The first upload is always the window containing frame 0. `ImageAnimationState`
  initializes `uploaded_window_start` to `Some(0)` and only re-uploads when the
  active frame crosses into another fixed 16-frame chunk.
- CPU cost is the explicit tradeoff: after eviction, a later window may require a
  decoder walk from frame 0. The streaming implementation bounds memory but not CPU.
- Multiple independently-clocked nodes sharing one image key were already mutually
  conflicting in the old offset-only design; windowed upload does not worsen that
  structurally, but shared-image window oscillation remains a potential refinement.

## Validation plan

1. Release-build feather shell with `LIBCLANG_PATH=/usr/lib/llvm-14/lib` and
   `SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always` on this fresh VM.
2. Probe `/home/ubuntu/wltest/giftest.html` with a 200-frame 1024x768 GIF.
   Pre-fix reference from inc-221: RSS ~999MB vs blank baseline ~257MB.
   Success target: roughly ~300-350MB after the first window and no return toward
   ~1GB across loop boundaries.
3. Verify animation still advances visually across at least one 16-frame boundary
   and across loop wraparound.
4. Re-run inc-222 DOM-removal probe. Expected residual is now bounded to the
   current uploaded window plus encoded bytes, not the full all-frames buffer;
   complete key reclamation remains a separate defect if it still persists.

## Current implementation status

Code edited and committed on branch `devin/inc-228-animated-image-window` as
commit `21d610357d4` (`images: bound animated image uploads to frame windows`).
`cargo check` passed through feather shell-new on the fresh Linux VM using
`LIBCLANG_PATH=/usr/lib/llvm-14/lib SYSTEM_DEPS_DAV1D_BUILD_INTERNAL=always`.
The release build was still compiling/linking at the last banked state.

Probe state on this VM:
- fixture directory `/home/ubuntu/wltest` (not `/tmp`; fresh VM state);
- generated `/home/ubuntu/wltest/biganim.gif`: 200 GIF frames at 1024x768 logical
  canvas, 10fps, 6.3MiB encoded;
- `/home/ubuntu/wltest/giftest.html`, `/home/ubuntu/wltest/gifnav.html`,
  `/home/ubuntu/wltest/bigstatic.png` exist;
- HTTP server command: `python3 -m http.server 9421 --bind 127.0.0.1` from
  `/home/ubuntu/wltest` (currently started as a background process);
- RSS probe harness: `/home/ubuntu/wltest/measure_feather_rss.py`; usage
  `python3 measure_feather_rss.py http://127.0.0.1:9421/giftest.html 35 gif`.
  It launches `/home/ubuntu/repos/feather/shell-new/target/release/feather-ui`
  with `FEATHER_START_URL`, sums `/proc` VmRSS for matching feather processes,
  samples at 5/10/20/35s, and terminates them afterward.
- Do not run recursive `rustfmt` in the servo repo; it creates large unrelated
  formatting diffs. Keep edits focused.

Preliminary release measurements (single feather-ui process, this VM):
- `about:blank`: 245.4MB RSS at 5s/10s.
- static PNG probe: 260.3MB at 5s, 257.3MB at 10s.
- animated GIF probe: 382.6MB at 5s, 385.3MB at 10s, 383.2MB at 20s,
  390.8MB at 35s. This is stable across multiple 16-frame window crossings and
  loop wraparound, versus the inc-221 pre-fix measurement of ~999MB.
- `/proc` comparison at ~8-20s: blank total anonymous RSS ~110.9MB vs GIF
  ~257.4MB (+146.5MB). The excess is larger than one raw 16-frame window
  (~50.3MB), plausibly because WebRender/painter/software texture paths keep
  additional copies or generations; the remaining copy topology is not yet
  fully attributed. Result is still a ~2.6x reduction from the pre-fix probe.
- CPU cost measured on the large probe: ~123% of one core at wall-clock 20-25s
  and ~115% at 32-37s. This includes normal large-image animation cost plus
  streaming re-decode; no pre-fix control has been measured on this VM.
- Visual smoke under Xvfb confirmed the animated GIF renders and changes
  (full-screen RMSE ~9.7% over 4s). However the testsrc timestamp regressed
  from frame 15 to frame 10 between two captures four seconds apart. Leading
  hypothesis under validation: WebRender may still be displaying the initial
  0-15 window at positive offsets after window advancement (which would exactly
  show frame 10 for active frame 26/42/...), or streaming window decode may be
  misindexed. A controlled 40-frame solid-color GIF probe was in progress at
  `/home/ubuntu/wltest/colortest.html` when this state was banked.
- Onboarding interfered with visual validation on this fresh profile. It is now
  bypassed via `/home/ubuntu/.config/feather/prefs.txt` containing
  `onboarded=2` and `splash=0`. Xvfb validation uses display `:99`.
- Controlled-color probe result: 40-frame GIF, 500ms/frame. Captures at 3/5/7/9s
  showed frames approximately 3/8/12/16 (correct real-time progression), but
  11/13/15s showed frames 4/8/12. That is exactly active-frame-minus-window-start
  indexed into the initial 0-15 window, so either painter/WebRender is still using
  the first window after the first window crossing, despite the first crossing
  apparently rendering frame 16 once, or there is a race/reversion in the update
  ordering. A standalone image-crate reproduction of the streaming window decode
  (`/home/ubuntu/wltest/decodecheck`) confirmed `decode window 16..32` starts with
  exact frame16 pixels `[0,255,102,255]`; the streaming decode indexing logic is
  correct for this GIF.
- Diagnostic result: `FEATHER_ANIMWIN_DEBUG=1` showed the window upload being
  produced (`active=16 window=16 bytes=4194304`) but no painter-side
  `UpdateImage` log. Root cause identified: the first implementation reused
  epoch-less `ImageUpdate::UpdateImage`, but the paint update router treats
  every epoch-less `UpdateImage` as a coalescable video-frame payload. Worse,
  each subsequent `UpdateImageForAnimation` removed and dropped that staged
  payload before it could flush. Thus WebRender retained the initial 0-15
  window exactly as the color probe inferred.
- Fix validated in release build: new `ImageUpdate::UpdateAnimatedImage`
  variant. The coalescing router treats it as ordered/structural, painter
  replaces the animation-cache Arc and WebRender image data, and the animation
  manager uses it for window replacement. `FEATHER_ANIMWIN_DEBUG` logging and a
  unit test for `decode_animated_image_window` are present.
- Controlled-color validation (`/home/ubuntu/wltest/validate_animwin.py`, Xvfb
  `:99`, release binary, 40-frame 256x256 hue-wheel GIF) sampled the image center
  at 2s intervals: displayed nearest frame indices were `5, 9, 13, 17, 21, 26,
  30, 34` at t=3..17s. No modulo-16 collapse occurred after the first crossing.
  Diagnostic logs showed both window uploads and both painter replacements:
  `active=16 window=16 bytes=4194304` and `active=32 window=32 bytes=2097152`,
  each followed by `ANIMWIN painter animated update`. This is positive visual
  confirmation that replacement uploads now reach WebRender and that subsequent
  offsets are interpreted relative to the newly resident window.
- Validation runtime RSS for the small controlled-color page was roughly
  272-280MB across the probe. (That probe is a correctness signal, not the
  large-image memory benchmark.)
- Large-image release-build memory validation on Xvfb `:99` with
  `giftest.html` / `biganim.gif` (200x1024x768 frames, 6.3MiB encoded):
  total process RSS was 365.6MB at 5s, 366.0MB at 10s, 355.8MB at 20s, and
  365.6MB at 35s. This is stable across repeated window replacements and inside
  the original target range (~300-350MB modulo runtime variance), versus the
  pre-fix ~999MB inc-221 probe.
- The earlier 677MB reading was an invalid harness invocation: `--help` was
  accidentally passed as the launch URL and the probe used the real desktop
  display rather than the controlled GIF page. Refuted as a measurement
  artifact, not a memory regression.
