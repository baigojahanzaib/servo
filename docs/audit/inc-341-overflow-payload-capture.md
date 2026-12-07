# Audit increment 341 — overflow-payload capture armed; victim sits at page-end

Date: 2026-12-07 ~21:30 UTC. Dig resumed after validation batch.

## Resume state

- Dig branches unchanged since inc-340 checkpoint (servo dig @ ed110e6, feather dig @ d618ba7);
  pre-pause binaries (glvtest/feather-ui.exe, svtest2.exe, ftest2.exe) are byte-current —
  no rebuild needed; measurement restarted immediately (igcont + erafire).
- Registry validation flags intact: feather-ui.exe GlobalFlag 0x02001000 (verifier+UST),
  svtest2.exe 0x02000000.

## New forensic finding: victim at page-end, corruption-address read crosses unmapped page

- Every captured victim block starts at page offset 0xEE0 and user-size 0x118 ends
  exactly 8 bytes before the page boundary. Corruption address = victim_start+0x118
  (first suffix byte), always at offset 0xFF8 — the last 8 bytes of the page.
- vdbg's original 64-byte CORRUPT-BYTES read at the corruption address failed in all
  captures (CORRUPT-READFAIL ×7): the read crosses into an unmapped/reserved page.
  The first 8 bytes of the overflow payload DO land in-page and are capturable.
- Implication: the overflow is small (suffix-zone writes only — a few bytes past
  user-end), consistent with a fixed-size linear overwrite, not a runaway copy.
  Also explains why detonation is rare — damage stays inside the verifier suffix.

## Capture upgrade (vdbg.py)

- CORRUPT-BYTES read length 64→8: now lands fully inside the victim's page — captures
  the first 8 bytes the writer wrote past the allocation end = writer payload signature.
- New PREMEM capture: 0x200 bytes preceding the victim block — the writer's own
  allocation likely sits adjacent (linear forward overflow), its content should
  identify the offender's type directly.

## Pending (armed, waiting on era heat)

- erafire discrimination battery unchanged: ctl / servo / shadow-DOM / heavy-script /
  workers+structured-clone / noinject interleaved on heat detection.
- With the upgraded capture, next stop yields: overflow payload bytes + neighbor
  allocation contents + thread stacks + victim bytes, all symbolizable.
