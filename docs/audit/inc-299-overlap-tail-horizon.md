# inc-299 — overlap-tail horizon follow-up

## Evidence

Merged inc-298/#747 eliminated the corruption in one 58s dQw run but not in the Big Buck Bunny control. The Big Buck run (`/home/ubuntu/wltest/inc298c-bigbuck.log`) still hit one matroska large-block corruption at media time ~34s, followed by player recreation. Playback recovered and continued to ~59s.

That run exercised suppression heavily: 1631 exact duplicate appends and 183 contained-overlap appends were skipped, but zero partial suffix/prefix trims occurred. The likely mechanism is tail horizon loss, not KMP failure: YouTube retransmits differently fragmented chunks that start far behind the current byte-stream edge. The 768KiB tail covers only a short audio history at measured bitrates. Deep overlap chunks are neither contained in the tail nor suffix/prefix matches at the current edge, so some retransmitted bytes still concatenate into the demuxer.

## Experiment

Raise the bounded accepted-byte tail from 768KiB to 2MiB per SourceBuffer. This remains small compared with video decode memory while covering substantially longer lower-bitrate audio retransmission horizons. Validation must compare corruption count, overlap trim/contained counts, playback progress, and memory cost. If corruption persists, the next mechanism is stream-position keyed duplicate tracking or media-time/coded-frame overlap filtering rather than further tail growth.

## 2MiB validation

Exact experimental build validation on Big Buck Bunny (`/home/ubuntu/wltest/inc299-bigbuck.log`, 58s):

- 540 contained-overlap appends skipped (vs 183 with 768KiB);
- 185 exact duplicate appends skipped (vs 1631);
- zero partial trims observed;
- zero matroska corruption errors (vs one at ~34s with 768KiB);
- one presenter generation, zero criticals, zero panics;
- decoded video PTS advanced continuously to 56s with no repeated-PTS steps;
- playback currentTime samples advanced 11.65→38.92 and buffered reached 66.1s.

This strongly supports the horizon theory: the 768KiB tail was too short for YouTube's deep retransmission overlap, so overlap bytes escaped detection; making more of those chunks contained in the accepted tail both prevented corruption and reduced the exact-retry feedback volume. The lack of trims again means boundary-crossing chunks were not encountered in this sample.

A separate event-latency probe is running because YouTube retransmission is still a feedback symptom rather than normal browser behavior; append completion-event starvation remains a possible root amplifier.
