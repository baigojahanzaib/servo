# Audit increment 77 — master table refresh: folding verified verdicts into the base inventory

Linux lane, 2026-12-02. The completeness-audit master tables had drifted stale — rows still carried pre-verification verdicts for items the fleet has since closed. Corrections applied directly to `docs/completeness-audit.md` base tables, each traceable to a verified increment:

| row | was | now | evidence |
|---|---|---|---|
| Service workers | PARTIAL | IMPLEMENTED-core | offline-first PWA verified server-dead (inc-69); residual is clients-API/controllee-claiming (structural) |
| CacheStorage | PARTIAL | IMPLEMENTED | full API verified incl. offline cold-boot (inc-69/72) |
| MediaSession | PARTIAL | IMPLEMENTED-linux | shell MPRIS bridge verified end-to-end, Linux media keys work (feather#700) |
| Autoplay policy | PARTIAL | IMPLEMENTED | defect 7 exonerated — viewport geometry, not engine (Windows lane live introspection) |
| Fullscreen | PARTIAL/untested | IMPLEMENTED | servo#368 end-to-end + inc-75 spec-correct TypeError rejection |
| WakeLock | PARTIAL | IMPLEMENTED-spec-visible | inc-74 shell auto-grant fix; live sentinel verified |
| USB/HID/Serial | ABSENT | INTENTIONAL-SHELL | inc-76 — presence-only shells by design (#251 anti-fraud) |
| Ranked #6 SW completion | open | substantively done | inc-69 |
| Ranked #7 autoplay | open | closed/exonerated | scoreboard evidence |
| Ranked #8 a11y | unverified | Linux bridge shipped | feather#689 AT-SPI merged; remaining question is node-coverage completeness, not existence |

## Effect on the master priority list

The genuinely-open P1+ items narrow to: MSE large-seek (architectural), IDB conformance verification, EME (upstream-scale), WebRTC transport (upstream-scale), compositor-driven animations (structural), a11y node-coverage completeness (verification). Everything else in the old top-8 is closed or exonerated.

Note the pattern this refresh confirms: **the audit's open-item list is dominated by upstream/architectural-scale items** — the lane-scale verification surface within the existing inventory is nearly exhausted, consistent with the Linux lane's strategic-state reports.
