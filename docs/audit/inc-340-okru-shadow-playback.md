# inc-340/341 — ok.ru playback reproduction and seek-storm attribution

## Result

The ok.ru video-collapse defect did **not** reproduce locally on current `feather-engine`.
Playback itself is functional in the controlled anonymous reproduction, and the earlier
`hasVideo:false` probe result was a probe artifact: the player is inside shadow DOM.
`document.querySelector('video')` cannot see it; validation must recursively traverse
`shadowRoot` trees.

Deep shadow-DOM validation showed a real playing media element:

- exactly one nested `<video>` element;
- `readyState=4`, `paused=false`, `videoWidth=640`, `videoHeight=360`;
- zero panics and zero GStreamer criticals;
- `gl-zero-copy` active;
- present intervals generally around 27–34 ms, with compositor/egui work only a few ms;
- Servo UI-spin phases remained microsecond-scale per spin.

## Controlled fresh playback and seeks

After clearing stored site state, normal playback progressed in real time. SourceBuffer
indexing was contiguous rather than inherently fragmented:

- video/mp4: one buffered range `0..132.966`;
- audio/mp4: one buffered range `0..94.526`;
- no internal gaps in either range.

A controlled forward seek from about 11.5s to 300s anchored at the first available media
around 286.76s and then progressed normally past 318s. A far controlled seek to 3000s
anchored around 2978.42s and then progressed normally past 3004s. Neither controlled seek
produced a corrective seek storm.

## Runaway seek evidence

A preserved-state run did produce a real runaway seek pattern. The media element advanced
hundreds of seconds per few wall-clock seconds, and engine logs showed repeated
forward-seek discard windows. JavaScript stack tracing pinned the writes to the ok.ru
player's own `jumpGap()` gap watchdog in
`https://st.okcdn.ru/static/one-video-player/0-3-79/one-video-player.js`.

Source inspection shows that `jumpGap()` inspects the player's buffer-manager gap model.
Those gaps are derived by comparing expected segment ranges with `sourceBuffer.buffered`.
When the current position lies in a tracked gap, the player seeks to the gap end plus ten
milliseconds. Thus the runaway is not spontaneous Servo seeking; it is the site reacting
to a gap model.

The preserved-state log had an important asymmetry: after a startup/resume seek near
3426s, video appends were indexed around 3420s while audio appends were indexed around
1819s. That ratio is close to 48000/90000 and initially suggested a fixed-timescale scan
bug. Direct append parsing refuted the simple version of that hypothesis:

- video init: track 1, `mdhd` timescale 90000;
- audio init: track 2, `mdhd` timescale 48000;
- media fragments carried the matching track ids;
- current scanning code already parses per-track timescales.

Accordingly, no timescale fix is justified without a fresh reproduction that captures the
raw high-time audio `tfdt` values. The current evidence is consistent with a
state-dependent startup/resume or buffer-manager mismatch, not a proven fixed-90k scanner
bug.

## Current conclusion

The original real-hardware ok.ru CSS collapse remains hardware-verification work; it is
not reproduced by the current Linux software-rendered path. Local media correctness is
substantially better than the original report: video is present, styled page state remains
intact, and controlled seeks stabilize.

The open media defect lead is the state-dependent `jumpGap` storm above. It should be
reproduced by restoring a high playback position before initial player startup while
logging raw audio/video `tfdt` values, source-buffer ranges, and whether the player fetches
the correct audio segment. Do not treat this as a generic timescale defect until that raw
evidence exists.

## Artifacts

- `/home/ubuntu/wltest/inc340-okru-deep.log`
- `/home/ubuntu/wltest/inc341-okru-seektrace.log`
- `/home/ubuntu/wltest/inc341-okru-sbtrace.log`
- `/home/ubuntu/wltest/inc341-okru-seek300.log`
- `/home/ubuntu/wltest/inc341-okru-seek3000.log`
- `/home/ubuntu/wltest/inc341-okru-mp4parse.log`
- `/home/ubuntu/wltest/one-video-player.js`
