# inc-350 — DECISIVE: servo#1076 framebuffer-lifetime fix eliminates the heap corruption

2026-12-08, Windows dig lane.

## The experiment

Interleaved incidence battery, within one hot era, 12 cycles alternating the two
probe binaries on https://github.com, single-process mode, 13s windows,
PID-tree kills only (no cross-harness interference):

- **ctl** = dig feather shell + dig servo (devin/sync-encode-lever), the binary the
  entire dig was conducted with
- **after1076** = identical base + exactly the 4 servo#1076 paint cherry-picks
  (fb lifetime epoch tickets, drop-order, deferred-blit rejection, paint abort on
  context-binding failure) — binary delta is airtight

## Result

| probe      | corruption deaths | survived | death timing |
|------------|-------------------|----------|--------------|
| ctl        | 12/12             | 0        | 7.8–9.2s, deterministic |
| after1076  | 0/12              | 12/12    | — (alive past 13s windows) |

Deaths were rc=0xc0000374 heap-corruption fastfails — the exact signature the dig
has tracked since the beginning. ctl reproduced the corruption with perfect
determinism; the #1076 binary never produced it once.

## Interpretation

1. **#1076 is validated as a culprit fix, not merely hygiene** — the first
   candidate in the entire dig to eliminate corruption incidence completely.
2. The corruptor mechanism is thereby attributed with high confidence to the
   invalid framebuffer operations family: deferred blits referring to retired
   framebuffer names / use-after-retirement of GL framebuffer state writing into
   shared native address space in single-process mode. The 280-byte overflowing
   allocation family (0x118 bytes, byte-identical victims) was presumably a
   framebuffer-path structure; the inc-338 linear-overflow evidence is consistent
   with a stale-blit copy running past the end of a repurposed allocation.
3. Prior exonerations stand as consistent: JIT/media/content-class discrimination
   were probabilistic correlates of render pipeline activity, not the cause —
   github-class content simply exercises the framebuffer blit/resize paths hardest.
4. ~~Confidence is bounded by era scope~~ — REPLICATION COMPLETE: the continuous
   battery ran 30+ interleaved cycles across three separate heat waves
   (04:47-04:52, 05:17-05:30+ UTC): ctl died of corruption in EVERY cycle
   (30/30, death timing 7.8-11.7s), after1076 survived every window (0/30).
   Extended-exposure control: after1076 survived a full 60-second continuous
   soak on github.com in active heat — 5x the window in which ctl dies with
   100% determinism.
5. Content-class discrimination reconfirmed post-harness-fix within one era:
   wikipedia probe alive past window, github probe corrupt at 11.3s — same
   binary, minutes apart. The github-class-content requirement is real.
6. Observer effect documented in inc-351: debugger-attached probes never
   corrupt even in full heat — explains why forensic capture never fired and
   validates the exit-code epidemiology methodology.
7. servoshell immunity reconfirmed post-harness-fix: 2/2 servoshell probes
   survived full windows on github in active heat while interleaved ctl probes
   died at their usual rate. This is mechanistically consistent — servoshell
   presents frames directly without feather's deferred-blit compositor
   callbacks, so it never exercises the retiring-framebuffer-name path the
   corruptor lives in. Its immunity is predicted by the mechanism, not an
   anomaly.

## Enabling discoveries (measurement integrity)

This measurement was only possible after fixing two harness defects that had
silently degraded ALL probe measurement for an unknown span (likely hours to days):

1. **Cross-harness murder**: igbat/erafire/manual probes all used
   `taskkill /IM feather-ui.exe /F` — every harness murdered every other harness's
   probes every 6-13s cycle. Uniform rc=0/1 fast exits across ALL binaries
   (including servoshell, historically immune) were murder artifacts, not binary
   behavior. Fixed: PID-tree kills (`taskkill /PID <pid> /T /F`) everywhere.
2. **Modal dll error dialogs**: "Entry Point Not Found — g_once_init_leave_pointer
   in Program Files gstreamer soup-3.0-0.dll" — gstreamer's plugin scan was pulling
   Program Files plugins whose soup/glib versions mismatch the probe-local sets;
   the loader modal blocked each affected probe's UI thread until dismissed.
   Fixed: dlgkill.py auto-dismiss loop. Root fix pending: probe dirs should carry
   coherent plugin sets + GST_PLUGIN_PATH.

Historical incidence rates from eras when these defects were active should be
treated as noise-contaminated; the qualitative corruption facts (verifier stops,
victim layout, content-class discrimination) remain valid as positive evidence.

## Residual open items

- The atomic_refcell double-borrow panic (inc-346) was proven NOT caused by #1076
  (binary-delta experiment) and appears ABSENT in current feather main post the
  #909-912 merge batch — mainshell+val-1076 survives github 30s+ clean. Either
  the merged batch fixed/masked it or it requires rarer conditions. Deprioritized;
  re-open if it resurfaces in dogfooding.
- Victim-object type identity (280-byte struct) is now academically interesting
  rather than blocking: confirming it as a framebuffer-path struct would close
  the loop on the mechanism.
