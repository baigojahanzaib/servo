# Image upload eviction-marker retirement — native acceptance

## Finding
The raster cache remembers WebRender image keys whose uploads have been evicted so it can restore them on a later cache hit or scroll. The reviewed implementation removed completed image entries, or discarded/cleared the whole completed cache, without removing those markers. Re-upload only consults completed entries; retired markers therefore have no usable source and can accumulate.

Retire the old marker on replacement (unless the new raster retains the same key), individual completed entry removal, bulk discard, and full clear. Leave upload/deletion messages and live image restoration unchanged. This patch is stacked on #1048 because it touches the same cache teardown paths. The global geometry registry is addressed independently by #1057.

## Acceptance
- Build the parent branch of #1048 and this stacked head, using matching native compiler, features, shell and release settings.
- Run `cargo test -p servo-net --test main evicted_upload_key_retirement`. Two integration tests use a two-frame GIF, exercise the actual animated-image release and re-upload methods, and check individual removal, preservation of other markers, discard, clear, and repeated cleanup.
- Run the existing image-cache integration suite and relevant animated-image, image-loading and layout WPT groups.
- In a disposable native profile, use a local fixture which loads and removes distinct animated images, then revisit cached images before removal. Compare marker counts against the actual completed raster entries. Repeat 100 cycles; hidden-tab discard and permanent pipeline destruction should leave zero obsolete markers. Keep other tabs live throughout.
- Confirm re-upload works when returning to visible images, and no blank image, animation regression, crash, or unintended repeat fetch occurs. Compare process-tree memory and scroll/frame latency with the parent build. The marker count is not a measurement of GPU resource memory.
- Retarget and review after #1048 merges. No change to eviction thresholds or decoded-image budget.

## Evidence boundary
Source edits and two Rust integration tests added; a local Python/Pillow check decoded the inline GIF as two frames and confirmed its second frame is blue. The Rust tests, native build, browser rendering and RAM benefit have not yet been verified.
