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
