# Audit increment 70 — whatsapp visual verification: QR renders; "database error" was legacy-profile corruption

Windows lane, 2026-12-02. Empirical verification via the PrintWindow capture harness (`work/vishot.py`).

## Verdict

**WhatsApp web bootstrap is HEALTHY on tip with a clean profile.** Full QR code rendered, scan-to-login instructions fully painted, zero database-error banner. Screenshot evidence: `wa_clean_0.png` (capture attached to the session/PR trail).

## The discrimination experiment

First capture on the shared probe profile (`wa_visual2_0.png`, 70s boot wait) showed:

1. A red banner rendered by whatsapp itself: **"A database error occurred on your browser. Please relink your device."**
2. QR area stuck on a spinner.
3. URL redirected through `?post_logout=1` — whatsapp had detected broken local state and force-logged the session.

Experiment: moved `clientstorage/` (the IDB storage tree, 4.9MB) and `session.json` aside, killed all instances, re-probed with identical parameters. Result: **QR renders in full, no banner, clean boot** (`wa_clean_0.png`).

## Root-cause attribution

The corrupted state was written by **pre-fix-era engine binaries** — the shared probe profile accumulated whatsapp IDB writes across months of probing, spanning:

- the write-never/read-never index era (pre-[#335](https://github.com/baigojahanzaib/servo/pull/335)): index tables never populated, index reads impossible;
- the non-atomic-put era (pre-[#353](https://github.com/baigojahanzaib/servo/pull/353)): unique-violating puts left partial object rows + orphaned index entries;
- the no-backfill era (pre-[#347](https://github.com/baigojahanzaib/servo/pull/347)): indexes created in versionchange migrations never populated for existing records.

Whatsapp is exactly the IDB-heavy app class these fixes target — its bootstrap reads and migrates a large encrypted-store schema at login. On the fixed engine with clean state, the chain works end-to-end. This is the first real-world app-level validation of the IDB arc (#335 + #347 + #353): whatsapp's own integrity checks pass on a fresh profile.

## User-facing upgrade consideration (flagged for coordinator)

Real users upgrading build 6 → build 7 will carry the same legacy-corrupted IDB state. Expected symptom: whatsapp (and possibly other IDB-heavy apps) shows "database error — please relink" on first boot after upgrade. Impact is mild for whatsapp — relinking is the normal scan-QR-again flow and the error message itself tells the user what to do — but other apps may fail less gracefully. Options:

1. Accept + document in build-7 release notes (cheapest; alpha product).
2. Shell-side migration step: wipe or quarantine `clientstorage/` on first boot of a build whose storage format/integrity expectations changed. Cheap to implement (a version stamp file), but destroys data some apps could have used fine.

Recommendation: option 1 for build 7, option 2 if the fleet later ships a storage-format-breaking change.

## Harness lesson banked (probe hygiene)

The clean-profile re-probe initially hung for 10+ minutes: three zombie `feather-ui.exe` instances (from earlier captures) were still alive sharing the same profile — they recreated `clientstorage/` mid-experiment and raced the fresh boot. Fixed permanently: `work/vishot.py` now runs a pre-boot kill-verify loop (up to 4 iterations of taskkill + tasklist verification) plus tlsproxy cleanup before every capture run. Rule reconfirmed: **every probe harness must terminate-and-verify prior instances before booting** — counting kills is not enough, verify termination.

## Symptom index

- symptom: whatsapp shows "A database error occurred on your browser" banner + QR never materializes → suspect: legacy-corrupted `clientstorage/` from pre-fix engine writes, NOT current engine. Verify by wiping clientstorage + session.json and rebooting. If reproducible on a clean profile, escalate to IDB implementation (#335/#347/#353) — that would be a real defect.
- symptom: vishot/probe hangs indefinitely without capturing → suspect: zombie feather instances sharing the profile; check `tasklist //FI "IMAGENAME eq feather-ui.exe"` for multiple instances; vishot now self-cleans pre-boot.
