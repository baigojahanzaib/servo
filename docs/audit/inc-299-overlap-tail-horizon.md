# inc-299 — overlap-tail horizon follow-up

## Evidence

Merged inc-298/#747 eliminated the corruption in one 58s dQw run but not in the Big Buck Bunny control. The Big Buck run (`/home/ubuntu/wltest/inc298c-bigbuck.log`) still hit one matroska large-block corruption at media time ~34s, followed by player recreation. Playback recovered and continued to ~59s.

That run exercised suppression heavily: 1631 exact duplicate appends and 183 contained-overlap appends were skipped, but zero partial suffix/prefix trims occurred. The likely mechanism is tail horizon loss, not KMP failure: YouTube retransmits differently fragmented chunks that start far behind the current byte-stream edge. The 768KiB tail covers only a short audio history at measured bitrates. Deep overlap chunks are neither contained in the tail nor suffix/prefix matches at the current edge, so some retransmitted bytes still concatenate into the demuxer.

## Experiment

Raise the bounded accepted-byte tail from 768KiB to 2MiB per SourceBuffer. This remains small compared with video decode memory while covering substantially longer lower-bitrate audio retransmission horizons. Validation must compare corruption count, overlap trim/contained counts, playback progress, and memory cost. If corruption persists, the next mechanism is stream-position keyed duplicate tracking or media-time/coded-frame overlap filtering rather than further tail growth.
