# inc-288 — build7 real-hardware ANGLE crash: regression dig

## Status

Regression dig in progress. Two hotfix test binaries distributed for
on-hardware verification; awaiting verdict.

## Symptom

build7 (`v0.1.0-alpha-build7`, servo c8086deb23f, feather 2262367) crashes
deterministically on real hardware (RTX 3060 laptop, Windows) within seconds of
every launch: access violation inside `libGLESv2.dll` (ANGLE) at fixed fault
offset 0x1e4a6a (exception 0xc0000005 then 0xc000041d). The process allocates
~858MB before dying, so content has begun loading. The Nov-30 alpha (servo
612975f1) is stable 30s+ on the same machine — regression is inside the
build6/build7 delta (servo 4ff8c72..c8086deb23f, 456 commits), not machine or
driver. The vendored ANGLE dll is byte-identical across builds, so the defect
is misuse-by-caller, not an ANGLE regression. The Windows VM cannot reproduce:
its GPU is the software D3D11/WARP path, which is lenient about
cross-thread/surprise texture lifetimes where real drivers are not.

## Eliminated

- compositor transform animations (#679): verified `layout_compositor_transform_animations_enabled`
  defaults false; the shell only opts in via env var. Not active in build7.
- GL-media zero-copy wiring: pre-build6 (feather #593 era); not in the delta.
- memory-pressure delivery (#780): macOS-only path.

## Suspect ranking

1. servo #671/#674/#676 — animated-image upload bounding/eviction chain.
   Evicting and re-uploading GL-backed image keys while the driver
   asynchronously consumes them is the classic works-on-WARP /
   crashes-on-real-hardware pattern. The chain already produced one
   use-after-delete crash class on-VM (inc-232: keys deleted while still
   referenced) — the same fragility one indirection deeper reaches the driver
   on real hardware. Also: among direct paint/compositor texture-path changes
   in the window, this chain is essentially the only texture-lifecycle change.
2. servo #666 — display-list retransmit suppression. If suppression drops a
   texture-upload-bearing frame the compositor still references, same crash
   class one level deeper.
3. servo #680 — arena purge after pressure GC. Introduces no bug but
   weaponizes latent use-after-frees by actually decommitting memory.
4. servo #665 — rIC piggyback frame-scheduling change. Timing shift exposing
   latent races; weakest mechanism.
5. (unranked watch item) servo #489 — defer media player creation for detached
   media elements. Changes when GL-media surfaces materialize; relevant only if
   the crash is media-initiated.

## Test binaries

Distributed as prerelease `v0.0.0-hotfix-test` on the feather repo:

- hotfixA: build7 tip with #671/#674/#676 reverted (branch
  devin/hotfix-test-imgchain)
- hotfixB: hotfixA plus #666 reverted (branch devin/hotfix-test-imgchain-plus666)

Test procedure: install build7, drop the exe over the installed feather-ui.exe.

## Decision tree

- A stable -> image chain confirmed; ship hotfix from the A revert (or narrower
  surgical fix), accept temporary regression of the animated-image RAM bound.
- A crashes, B stable -> #666 involved.
- both crash -> archaeology missed it; build the GL-diagnostic instrumented
  binary (glGetError checkpoints + texture-lifecycle logging around
  upload/evict/present).

## Note

The reverts are test instruments, not the proposed final state — the revert
reintroduces the unbounded animated-image memory problem the chain fixed. If
the chain is confirmed, the correct hotfix is the narrowest correct eviction
disable, and the proper fix is a lifetime audit of the reupload path.
