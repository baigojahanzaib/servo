# Audit increment 293 — ok.ru DASH stall and `activeSourceBuffers`

## Target

Real-hardware report: `https://ok.ru/video/9655155100317` shows no video while audio-like playback state continues, followed by page render collapse. The first Linux-lane task was a mechanism pin, not a site-specific workaround.

## Environment correction

The VM initially lacked the GStreamer runtime and produced `Missing dependency: playbin3` plus a Flash fallback. That run was invalid evidence. After installing `gstreamer1.0-tools`, `gstreamer1.0-plugins-base`, `gstreamer1.0-plugins-good`, `gstreamer1.0-plugins-bad`, and `gstreamer1.0-libav`, the real DASH/MSE path reproduced a black player while the rest of the page remained styled.

## Measured behavior before the fix

Feather network/media log (`/home/ubuntu/wltest/okru/gst-interactive.log`):

- exactly one init+index byte-range request per track:
  - video `bytes=0-5559` (5560 bytes),
  - audio `bytes=0-5416` (5417 bytes);
- exactly one corresponding appsrc buffer per track, with no timestamps;
- zero media-fragment byte-range requests;
- zero `[mse] video sample` lines;
- zero `[mse-append]` indexed media ranges.

Chrome control netlog (`/home/ubuntu/wltest/okru/chrome-netlog.json`) makes the intended next step explicit: after the same init+index requests it requests video media at `bytes=5560-1631498`.

## Format correction

The main playback URL is DASH on-demand (`application/dash+xml`), not the HLS playlist also exposed by the page. The MPD is `/home/ubuntu/wltest/okru/manifest.mpd`. Its `SegmentBase` values exactly explain the requests:

- video initialization `0-895`, index `896-5559` → combined `bytes=0-5559`;
- audio initialization `0-836`, index `837-5416` → combined `bytes=0-5416`.

The fetched payload is ordinary fmp4 metadata: `ftyp+free+moov+sidx`. The sidx is version 0 and simple (video timescale 90000/386 references; audio timescale 48000/379 references). Codec exoticism and sidx complexity are refuted.

## Refuted hypotheses

1. **Codec/support failure** — refuted. Feather reports support for the relevant fmp4 H.264/AAC types, and the media is ordinary H.264 + AAC.
2. **Generic MSE append/updateend failure** — refuted by exact-byte control. `/home/ubuntu/wltest/mse-event-probe.html` appends the exact ok.ru init bytes, receives `updatestart`, `update`, and `updateend`; appending exact media bytes then produces FLOW, video samples, `loadedmetadata`, `loadeddata`, and `playing`.
3. **SpiderMonkey/DataView inability to parse the sidx shape** — refuted by `/home/ubuntu/wltest/sidx-parse-probe.html`; exact equivalent parsing yields 386 sensible segment references.
4. **Missing HLS fetch as the primary pin** — refuted as a misclassification. The player is using DASH progressive byte ranges; the HLS playlist is not the active path.

## Mechanism pin

The ok.ru player's buffer manager tests whether a SourceBuffer is usable with logic equivalent to:

```js
mediaSource.readyState === "open" &&
Array.prototype.some.call(mediaSource.activeSourceBuffers, sb => sb === sourceBuffer)
```

If the SourceBuffer is absent from `activeSourceBuffers`, `maintain()` returns before selecting or fetching media segments. That is exactly the observed stall.

Exact control comparison after appending only ok.ru video init bytes:

- Chrome: `activeSourceBuffers.length == 1`, `sourceBuffers.length == 1`, `buffered.length == 0`;
- Feather before fix: `activeSourceBuffers.length == 0` both after init and even after media appends.

Servo's `MediaSource` constructed an empty active list but never populated it. This is the mechanism-level defect. It is not ok.ru-specific: WPT `media-source/mediasource-activesourcebuffers.html` directly covers the missing behavior.

## Implementation in this increment

This branch implements the interoperable baseline:

- activation when an initialization segment is appended;
- active-list ordering matching `sourceBuffers` order rather than append completion order;
- `addsourcebuffer`/`removesourcebuffer` events on the active list;
- removal from active list in `removeSourceBuffer`.

This is deliberately not the complete track-selection semantics. WPT also covers audio/video track enabled/selected state, but Servo does not yet expose SourceBuffer audioTracks/videoTracks. That broader track machinery remains follow-up; the baseline activation is the part required by the pinned ok.ru failure.

## Validation

`cargo check` passes and the final release build completes.

Exact-byte control (`/home/ubuntu/wltest/inc293-control-final.log`):

- immediately after `addSourceBuffer`: `sourceBuffers=1 active=0`;
- after the exact ok.ru init append is accepted: `addsourcebuffer` fires and `activeSourceBuffers.length` becomes 1 before `updatestart`/`updateend`;
- after the exact media append: active remains 1, buffered becomes 1, `loadedmetadata`, `loadeddata`, and `playing` fire;
- video samples flow normally.

Ordering control (`/home/ubuntu/wltest/inc293-order-final.log`): with audio added before video but video appended first, active order still follows `sourceBuffers` order (`active=2 firstIsAudio=true secondIsVideo=true`), matching the WPT ordering requirement.

First full ok.ru validation on the same activation behavior (`/home/ubuntu/wltest/inc293-okru.log`, screenshot `/home/ubuntu/wltest/inc293-okru.png`):

- continuation and media ranges are requested (`bytes=5560-1631498`, `bytes=5417-1526984`, and later ranges);
- 50 video-sample and 39 audio-sample log lines in 65 seconds;
- presenter advances continuously (presented count reaches 1387 by ~58 seconds);
- screenshot shows real video pixels at playback time ~00:17 with surrounding page CSS/layout intact;
- no CSS/render collapse reproduced in that run.

Final exact-commit ok.ru confirmation (`/home/ubuntu/wltest/inc293-okru-final.log`, 42-second run): media byte ranges continue far beyond init, 278 video-sample and 30 audio-sample lines, 11 FLOW lines, no panic/GStreamer critical, and presenter output reaches media-time ~231s. The runahead/fast pacing visible in those timestamps is a separate pre-existing media-clock/seek pacing concern, not evidence against the activeSourceBuffers pin; the pre-fix state had zero continuation bytes and zero video samples.

## Remaining honest negatives / follow-ups

- This is baseline activation semantics, not complete MSE track-selection semantics. SourceBuffer `audioTracks`/`videoTracks` and enabled/selected-driven activation remain unimplemented.
- The absence of collapse after playback starts suggests the collapse was downstream of the starved/broken playback path, but real-hardware confirmation is still required before calling that symptom closed.
- Coordinator reporting through `devin_session_interact` remains blocked by HTTP 403 Unauthorized.
