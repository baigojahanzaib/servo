# Bytecode-cache (mozjs stencil path) — empirically verified live on windows tip

## Backlog item

FLEET_BACKLOG item 6: "mozjs FFI stencil-compile wedge proper repair (localized
in servo#264) — would restore bytecode caching perf win." The repair already
landed (#319 ABI repair, #344 MSVC mangling, #357 enabled by default, #365
swept 15/15 clean). What was missing: empirical proof the cache actually works
end-to-end at runtime on windows. This is that proof.

## Method

FEATHER_BYTECODE_PROF=1 instrumentation (already in tree, logs at
`components/script/scripting/bytecode_cache.rs`). Boot wikipedia.org cold with
a fresh profile, kill, reboot with the SAME profile, compare logs.

## Result

Cold boot:

```
[bytecode-cache] MISS compile url=.../index-90ec2e9bbd.js src_bytes=27785 ok=true elapsed_ms=0.99
[bytecode-cache] ENCODE url=.../index-90ec2e9bbd.js xdr_bytes=38264 elapsed_ms=0.09
```

Second boot, same profile:

```
[bytecode-cache] HIT decode url=.../index-90ec2e9bbd.js xdr_bytes=38264 src_bytes=27785 elapsed_ms=0.05
```

The full pipeline is live: off-thread stencil compile → XDR encode → disk
persistence across process restarts → decode-hit on next boot. Decode at
0.05ms vs compile at 0.99ms for this small bundle — the win scales with
bundle size (real apps ship megabyte-scale JS where compile is tens of ms).

## Verdict

Item 6 is DONE end-to-end, verified empirically on windows current tip.
FLEET_BACKLOG item 6 can be struck.
