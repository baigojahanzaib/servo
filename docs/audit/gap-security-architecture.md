# Browser gap analysis §2 — security architecture vs big-4

Method: source-level inventory of servo's isolation model + feather shell wiring. Verdicts are architectural — exploit-resistance properties, not feature checkboxes.

## The structural picture

| Property | Chrome/Edge | Firefox | Safari | feather/servo |
|---|---|---|---|---|
| Content-process separation | YES — site-isolated renderer processes | YES — Fission site isolation | YES — WebContent processes | **NO** — feather runs servo's single-process multithread model; all tabs share one address space |
| OS-level sandbox on content | YES — seccomp-bpf + namespaces (Linux), job objects (Win), seatbelt (mac) | YES — same tier | YES — seatbelt, among the strictest | **ABSENT ENTIRELY** — no seccomp, no namespaces, no privilege reduction of any kind; every web content thread runs with full user privileges |
| Sandbox on GPU/media/other | YES, layered | YES | YES | n/a — everything is one process |
| Memory-safe implementation language | C++ (+MiraclePtr/rewrites) | mixed Rust/C++ | C++ | **YES — Rust across the entire engine** — the strongest single security property feather has: the use-after-free/overflow exploit classes that drive the majority of big-4 browser CVEs are largely compile-time-eliminated in safe-Rust components (caveat: large unsafe blocks in mozjs FFI, surfman/GL, gstreamer bindings) |
| Phishing/malware protection | Safe Browsing (all) | Safe Browsing | fraudulent-site warning | **ABSENT** — no Safe Browsing integration, no download scanning |
| Certificate validation | yes + rich interstitial UI | yes + UI | yes + UI | engine validates (env-flag opt-out test hook); shell UI surface minimal — no rich cert error page, no cert viewer, lock-icon semantics unverified |
| Mixed-content blocking | yes | yes | yes | engine-level, implemented upstream (unverified empirically in feather) |
| CSP | yes | yes | yes | implemented upstream (probe-verified in audit rounds) |
| Per-tab crash isolation (reliability, not security) | yes | yes | yes | YES — feather wired `hard_fail: false` + panic-hook recovery; per-tab pipeline teardown+reload works; extended with webgl panic containment (#374) |

## The honest security assessment

**Feather's security posture is dominated by one tension: Rust eliminates the vulnerability CLASSES, but the absence of sandboxing + process isolation means any single exploit that does land (via unsafe FFI paths — mozjs JIT bugs, GL/gstreamer memory corruption, or a logic bug) immediately has full user privileges with every tab's data in the same address space.**

Chrome's defense-in-depth model assumes memory corruption WILL happen and contains it: site isolation prevents cross-site data theft even with a compromised renderer, and the sandbox prevents system access even with full renderer control. Feather has neither layer: one mozjs exploit = full read access to every other tab's cookies, passwords-in-memory, and the user's filesystem.

**Quantified severity ranking vs big-4**: this is the widest gap in the entire browser comparison — wider than any feature gap — because it is architectural and affects every user of every site. Daily-driver impact, however, is paradoxically LOW for most users (most users are not targeted by browser exploits day-to-day) — see the master ranking, where this lands as a hard requirement for any real user base but not necessarily a blocker for personal daily-driving.

## What would closing it take (honest cost)
1. **Multiprocess** — servo HAS a `multiprocess` cargo feature (event loops in child processes). Status: bit-rotted/immature historically, never verified in feather. This is the prerequisite for everything else. Multi-session structural work.
2. **Site isolation policy** — process-per-site assignment logic on top of multiprocess. Upstream-scale design work; servo has none.
3. **Sandboxing** — no servo sandboxing scaffolding exists at all. Linux seccomp-bpf is the tractable start (the syscall surface content threads need is enumerable); mac seatbelt moderate; windows hardest. Multi-month architectural project even with multiprocess done.
4. **Safe Browsing integration** — lane-scale actually: the Safe Browsing API is a documented HTTPS API; a lookup-before-navigation layer in the net stack is weeks not months. The cheapest meaningful security win available.

## Positive differentiators worth keeping in view
- Rust memory safety across all safe components — structurally better than every big-4 engine outside their partial Rust rewrites.
- No legacy attack surface: no FTP, no legacy plug-ins, no XUL, no ActiveX-era anything.
- Small codebase (~1-2% of Chromium's) — auditability advantage.
