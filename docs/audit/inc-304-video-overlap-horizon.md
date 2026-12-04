# inc-304 — video overlap horizon experiment

## Defect

After inc-303, a 45-second YouTube validation run still produced one live
matroska demux corruption error:

```text
reading large block of size 75562222 not supported; file might be corrupt
```

The same run had heavy retransmission evidence: 1099 exact duplicate skips and
1250 contained-overlap skips. The 2 MiB append tail was designed around
lower-bitrate audio retransmission horizons; video byte streams can consume
that horizon in seconds, after which an old retransmitted fragment is no
longer byte-comparable and can be concatenated into the demuxer stream again.

## Experiment

Video `SourceBuffer`s now retain an 8 MiB overlap-comparison tail; audio and
other types retain the previous 2 MiB horizon. This is still bounded and small
compared with decode/compositor memory for a playing video, but it is a real
memory tradeoff and should be replaced by a compact byte-position index if the
mechanism proves correct.

## Validation

Exact-commit release validation: three sequential 45-second YouTube runs on
Xvfb. All three used `gl-zero-copy`; all three had zero matroska corruption,
GStreamer criticals, or panics. Runs 1 and 3 reached approximately 44 seconds
of audio/video samples. Retransmission pressure remained present in all runs:

| run | exact duplicate skips | contained overlap skips | corruption/critical/panic |
| --- | ---: | ---: | ---: |
| 1 | 353 | 656 | 0 |
| 2 | 96 | 427 | 0 |
| 3 | 198 | 673 | 0 |

## Honest scope

This is supporting evidence, not proof: the earlier corrupt run had even
heavier retransmission pressure, and network variability means these three
runs are not a controlled A/B experiment. The result is still mechanism-
consistent: video needs a longer byte-overlap horizon than audio, and no
regression appeared in normal playback. If corruption recurs with the 8 MiB
horizon, the next dig should implement byte-position-aware overlap indexing
rather than simply increasing memory again.
