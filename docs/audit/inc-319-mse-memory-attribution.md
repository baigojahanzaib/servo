# inc-319: MSE memory attribution on ok.ru

## Question

Real-hardware light use reached roughly 1.1GB RSS. This increment pins whether
that is a media-specific working set, an unbounded leak, or ordinary engine
baseline.

## Measurements

`FEATHER_MEMREP=20`, clean profile, ok.ru video, roughly 100 seconds. Values
are MB in the order: resident, anonymous rw-p, system heap allocated,
jemalloc allocated, JS malloc heap, memory cache, WebRender images.

| time bucket | resident | anon rw-p | system heap | jemalloc | JS malloc | memcache | WR images |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 736.87 | 457.79 | 255.43 | 141.98 | 26.96 | 16.54 | 2.43 |
| 2 | 1029.47 | 723.15 | 420.04 | 185.39 | 85.45 | 29.00 | 3.76 |
| 3 | 1017.82 | 714.95 | 430.87 | 182.30 | 89.61 | 30.48 | 3.76 |
| 4 | 1048.43 | 737.64 | 444.05 | 195.04 | 101.58 | 34.17 | 3.76 |

Final process RSS was 1191432 kB. The first media/startup ramp is large, but
after bucket 2 the report mostly plateaus with slower growth. This is not a
fast unbounded leak; it is a very large persistent working set plus slow growth.

Direct progressive MP4 control (`present-test.html`), same shell and display:

| time bucket | resident | anon rw-p | system heap | jemalloc | memcache | WR images |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 431.59 | 207.49 | 194.31 | 29.23 | 0.00 | 0.00 |
| 2 | 437.98 | 212.70 | 193.84 | 29.54 | 0.00 | 0.00 |

Final direct-video RSS was 450848 kB and stable.

## Mechanism pin

The MSE path has two large byte-retention layers for the same logical stream:

- script `SourceBuffer` retains up to `MAX_RETAINED_BYTES` = 48MiB per track
  for seek refeed;
- the GStreamer MSE appsrc queue allows `MAX_SRC_QUEUE_SIZE` = 50MiB per
  track.

Audio+video playback can therefore retain roughly 196MiB of stream bytes at
the two layers, before append tails (8MiB video + 2MiB audio), transient clone
traffic, demux/decode queues, GL texture backing, site JS, and engine baseline.
The appsrc-side comment already records uncapped growth from 144MB to 336MB in
under a minute before quota enforcement.

Memory reports show `SourceBuffer` at 27.10MB late in the ok.ru run, so script
retention is real but bounded well below the total RSS. WebRender images are
small and stable; this is not an image-cache/display-list memory bomb.

## inc-320 correction and controls

The first direct-video control above was 640x360, so the initial roughly
600MB direct-vs-MSE comparison was resolution-confounded. A generated
1920x1080 progressive H264 control (`present-test-1080.mp4`) instead reached
814436kB final RSS and was stable:

| time bucket | resident | anon rw-p | system heap | jemalloc | memcache | WR images |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 769.03 | 550.50 | 554.01 | 36.95 | 0.00 | 0.00 |
| 2 | 777.12 | 557.33 | 555.82 | 31.84 | 0.00 | 0.00 |
| 3 | 772.06 | 552.48 | 555.20 | 26.73 | 0.00 | 0.00 |

Thus most local video RSS is a resolution-dependent GStreamer/llvmpipe frame
working set, not MSE retention and not a leak. The ok.ru run is only roughly
250-400MB above the same-resolution local control, and that difference includes
site JS, MSE retention, higher bitrate/stream shape, ads/trackers, and any
true MSE-specific cost. Local llvmpipe backing stores textures in process
memory; this control is not directly predictive of real-GPU RSS.

Continuous appsrc instrumentation also refuted the queue-full hypothesis:
during the 1198MB ok.ru run, the two MSE appsrc queues held only about
1.4-4.8MB each against a 52.4MB cap. The cap can bound pathological stalls,
but normal playback does not sit anywhere near it.

## Interpretation

The strongest current interpretation is:

1. the large stable baseline is resolution-dependent video decode/texture
   working set, amplified locally because llvmpipe backing is process memory;
2. ok.ru adds substantial site/player JS (about 100MB malloc heap), memory
   cache, and MSE-side byte retention on top;
3. script retention is measurable (~27MB attributed in this run) but normal
   appsrc occupancy is small (~2-5MB per track);
4. slow residual growth after the plateau remains open but is much smaller
   than the initial working-set ramp.

Do not lower either MSE byte cap as a response to this evidence: neither cap
is the dominant normal-playback cost. Real-memory validation must happen on
the target GPU/backend; llvmpipe is useful for mechanism comparison but not
as a direct predictor of hardware RSS. The next useful reduction target is
therefore either redundant frame copies/texture conversion in the video path
or site/browser working set outside media, not the stream-byte quotas.
