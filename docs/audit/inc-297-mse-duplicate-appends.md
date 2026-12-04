# inc-297 — YouTube SABR exact duplicate MSE appends

## Evidence

A live YouTube watch-page probe monkeypatched `SourceBuffer.prototype.timestampOffset` and `appendBuffer` (`/home/ubuntu/wltest/inc297-hash-results.txt`):

- `timestampOffset` was never set nonzero; every append had offset `0.0`. The earlier “unimplemented WebM timestampOffset” hypothesis is therefore **refuted** for this YouTube path.
- Appends used `mode="segments"`.
- After normalizing overlapping eval samples, 31 unique append events contained 8 duplicate re-append events.
- Two video-track payloads recurred five times each at distinct wall-clock times:
  - 32,768 bytes at probe times 1766, 2471, 3795, 4054, 6897 ms;
  - 127,713 bytes at 1805, 2510, 3943, 4087, 6900 ms.
- The probe hash sampled the payload deterministically; equal size plus equal sampled hash across independent appends is strong evidence of exact retransmission, and the full implementation hashes the complete payload before suppressing it.

Engine evidence from `/home/ubuntu/wltest/inc295-fixed-youtube.log`: repeated zero-time WebM cluster ranges appeared dozens of times, and accepted video input rose far beyond realtime after player restart while presentation stayed near realtime. PR #744 reduced the downstream repaint flood, but input-side duplicate decode remained.

## Mechanism

Servo concatenated every `appendBuffer` payload directly into the demuxer byte stream. MSE overlap semantics make overlapping coded frames replacement/idempotent, not additive. Exact retransmitted slices therefore must not be concatenated again: doing so emits duplicate frames at identical timestamps, wastes decoder CPU, and feeds the backlog/pacing pathology measured on YouTube.

## Implemented mechanism fix

Each SourceBuffer now keeps full SHA-256 fingerprints plus lengths of the most recent 256 accepted append payloads. In `segments` mode with zero `timestampOffset`, outside init/reset/refeed discontinuities, an exact repeat of an accepted payload completes successfully without being pushed or indexed again. Normal append events still fire so player state machines observe a successful idempotent append.

The cache is deliberately conservative:

- init-carrying appends, pending resequences, and refeed diversions bypass suppression because exact bytes may be required to reconstruct demuxer state;
- sequence mode and nonzero timestamp offsets bypass suppression because identical encoded bytes may intentionally be placed at a new timeline position;
- seek, abort, remove, and mid-stream init resets clear the fingerprint cache.

Validation complete.

Deterministic fixture validation already passed on the exact release build: `/home/ubuntu/wltest/inc297-fixture.log` shows `[mse] skip exact duplicate append track=0 bytes=31065`, the duplicate append still completed with `updating=false`, playback started, and buffered end reached 15.01s after subsequent chunks. No panic/critical.


## YouTube validation

Exact-commit 42s YouTube watch run (`/home/ubuntu/wltest/inc297-youtube.log`):

- 331 exact duplicate appends suppressed;
- zero panics and zero GStreamer criticals;
- duplicate-driven repeated zero-time WebM append ranges largely disappeared from the engine index (15 indexed appends, only 3 parsed regressions versus dense repeated zero-range bursts before);
- accepted video input was 900 samples at media time 31.24s (~29fps, normal realtime cadence), versus the prior post-restart flood of roughly 3360 samples over ~16 seconds (~210fps input);
- presenter output advanced normally to media time ~31.7s at approximately realtime cadence.

This confirms exact duplicate MSE retransmission was a major input-side multiplier behind the YouTube lag arc. Remaining open work: non-exact overlap replacement (quality/ad transitions), player recreation causes, and real-hardware confirmation.
