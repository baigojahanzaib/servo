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
retention is real but does not alone explain the roughly 600MB direct-vs-MSE
difference. The dominant growth is spread across system heap, jemalloc, and
the site's JS heap. WebRender images are small and stable; this is not an
image-cache/display-list memory bomb.

## Interpretation

MSE playback has a mechanism-level memory amplification problem, but the next
step must distinguish these components before choosing a fix:

1. site/player JS growth (ok.ru reached 101.58MB JS malloc heap);
2. script-side retained bytes and append tails;
3. appsrc/demux/decoder queue working set;
4. GL texture backing, especially llvmpipe CPU-backed textures locally;
5. slow residual growth after the plateau.

Do not respond by blindly lowering either cap: retention exists because the
push pipeline needs refeed bytes across backward seeks, and the appsrc cap is
also a backpressure/quota boundary. The correct next instrument is per-layer
live-byte reporting: SourceBuffer retained, append tails, appsrc current
level, demux/decoder queue level if available, and live GL frame/texture
count/bytes.
