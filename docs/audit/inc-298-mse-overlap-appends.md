# inc-298 — non-exact overlapping WebM MSE appends

## Evidence

After inc-297 exact duplicate suppression, `/home/ubuntu/wltest/inc297-youtube.log` still ended with a matroska demux error: `reading large block of size 2550158439 not supported; file might be corrupt`, followed by player teardown/recreation.

The surviving append pattern shows non-identical overlap/regression rather than exact retransmission:

- video indexed forward through cluster time ~24.984s;
- later WebM appends regressed to `first=0.000` and `first=1.418` with different byte lengths/content from the initial appends;
- forward media then resumed at ~25.609–28.070s.

This matches representation/quality-switch overlap: YouTube re-appends already buffered media in a different encoded representation. MSE overlap semantics replace overlapping coded frames; they do not concatenate time backward through a live demuxer.

## Implemented approximation

The WebM indexer is now cloned for lookahead before bytes enter the pipeline. If a segments-mode/zero-offset WebM append's estimated end is entirely inside the already buffered end, the append completes successfully without being pushed or indexed. Fully overlapped appends therefore cannot drag the demuxed stream backward or multiply decode work. Partially overlapping forward extensions still pass through so forward progress is not dropped.

This is deliberately conservative:

- init/refeed/resequence discontinuities bypass suppression;
- sequence mode and nonzero timestampOffset bypass suppression;
- indexer state is committed only after an append is accepted by the engine;
- exact byte deduplication from inc-297 remains separate.

Open risk: append chunks are not guaranteed cluster-aligned. Skipping fully overlapped chunks may leave byte-alignment holes at the transition back to forward media; validation must distinguish improvement from merely different corruption. Byte-precise overlap trimming or a safe discontinuity reset remains the deeper fix if validation fails.

Validation pending.

## Browser control evidence

A Google Chrome control probe (`/home/ubuntu/wltest/chrome-mse-probe.json`, same YouTube watch page and append monkeypatch) recorded 47 append events and zero exact duplicate `(track, hash, size)` keys. Servo produced hundreds of duplicate/overlapped appends. Therefore YouTube overlap/retransmission is not inherent site behavior; it is at least partly a feedback symptom of Servo playback lag/stall. Overlap suppression may break the corruption/decode amplification loop, but the original lag/root stall remains a separate mechanism.

## First implementation result: timecode-range skipping is unsafe and refuted

The first inc-298 validation run (`/home/ubuntu/wltest/inc298-youtube.log`) suppressed 269 appends and playback advanced (currentTime 23.0→32.2, buffered 40→54.3), but still hit exactly one matroska large-block corruption and player recreation. More importantly, append sizes exposed the correct mechanism: retransmitted media is the SAME byte stream fragmented differently (for example 114688+16384+12364=143436), not merely a time-range overlap. Cluster-time range estimates are unreliable for arbitrary byte chunks because an append can start at time zero but carry many seconds of media; treating it as a 1s fully overlapped append can create byte-stream holes. That design is therefore refuted as unsafe even though it appeared to reduce input flooding.

## Revised mechanism: byte-precise overlap removal

The implementation now keeps a bounded 768KiB tail of the accepted byte stream per SourceBuffer. For normal segments-mode appends it uses KMP matching to:

1. skip an append entirely when its bytes are already contained in the recent accepted tail;
2. otherwise trim exactly the longest byte-identical overlap between the accepted-stream suffix and the incoming append prefix.

This handles differently fragmented retransmission without guessing media-time extents or dropping forward bytes. Init/refeed/resequence/sequence-mode/nonzero-timestampOffset paths remain bypassed. Exact whole-append dedupe from inc-297 stays in place because it is cheaper and covers exact retry bursts before byte matching.

Validation of the byte-precise version is pending.

## Byte-precise validation

Exact commit release validation: `/home/ubuntu/wltest/inc298b-youtube.log`, 58s YouTube watch run on Xvfb.

- 128 fully contained overlapping appends skipped;
- 87 exact whole-append duplicates skipped;
- zero partial suffix/prefix trims occurred in this run;
- zero matroska `reading large block` / `file might be corrupt` errors;
- zero GStreamer criticals and zero panics;
- media append indexing continued forward through at least 70s video / 63s audio;
- two presenter generations occurred, but unlike prior runs the second was not preceded by demux corruption/player error; stream recreation/adaptation remains a separate open mechanism.

The absence of partial trims means containment skipping was the exercised path in this run. The run validates the central premise that retransmitted overlapping chunks are byte-identical media-stream fragments and must not be concatenated. It does not yet prove the trim path on YouTube; that path is mechanism-complete for boundary-crossing chunks but had no observed boundary-crossing case in this sample.

Verdict: validated partial mechanism fix for corruption/decode amplification. Original YouTube lag/root stall and non-corruption player recreation remain open.
