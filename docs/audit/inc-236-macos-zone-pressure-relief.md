# macOS malloc-zone pressure relief

## Finding

Feather release-build verification disproved content-process jemalloc purge as a sufficient memory-pressure mechanism: after servo#680, the memory-pressure receipt fired exactly once, but RSS fell only about 6MB and then stayed flat for over 80 seconds in a no-system-pressure resident-fixture test.

Rust's global jemalloc allocator does not service allocations made directly inside C++ dependencies. SpiderMonkey typed-array backing stores can therefore be released into macOS system malloc zones rather than Rust jemalloc arenas. Purging jemalloc alone cannot return those pages.

## Change

On Apple platforms, `purge_arenas()` now also calls the public `malloc_zone_pressure_relief(NULL, 0)` API after the jemalloc purge. A null zone asks all system malloc zones to achieve maximal pressure relief. This complements rather than replaces the jemalloc purge.

## Verification

Runtime verification is pending in Feather's isolated no-system-pressure memory fixture. The acceptance criterion is a material RSS reduction after the single memory-pressure receipt, not merely receipt logging.
