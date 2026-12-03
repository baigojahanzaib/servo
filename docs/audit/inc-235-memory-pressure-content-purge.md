# Memory-pressure content-process purge

## Finding

macOS runtime verification showed that `notify_memory_pressure` now reaches the engine, but the content-process resident set remains nearly flat after GC in a no-system-pressure environment. The pressure path already purges jemalloc arenas in the constellation process and pipeline exit already purges arenas in script threads, but `ScriptThreadMessage::TriggerGarbageCollection` only ran SpiderMonkey GC.

SpiderMonkey empty chunks are controlled through `JSGC_MIN_EMPTY_CHUNK_COUNT`, but typed-array backing stores and other malloc-backed garbage are released into jemalloc arenas rather than JS chunks. Without a purge in the same content process, those pages remain RSS-resident as allocator cache even after the objects become unreachable.

## Change

`TriggerGarbageCollection` now calls `servo_allocator::purge_arenas()` immediately after `JS_GC`, matching the existing pipeline-exit memory-return path.

## Verification

Runtime measurement before this change: resident-fixture aggregate RSS was about 483MB before pressure receipt, dropped only about 4MB when the receipt was logged, then stayed flat at about 479MB for over a minute. Final verification after this change is in the Feather macOS memory-pressure audit.
