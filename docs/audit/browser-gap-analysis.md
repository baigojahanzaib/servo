# Browser gap analysis — feather/servo vs Chrome/Edge/Firefox/Safari

*2026-12-01, Linux lane. Master document ranking every gap by daily-driver impact. Sections: §1 shell features (gap-shell-features.md), §2 security architecture, §3 platform integration, §4 reliability, §5 performance, plus the completeness audit (engine web-platform coverage, inc-1..69).*

## Executive summary

Feather is **a strong browser core with a browser-shell feature set stuck at enthusiast-demo level**. The engine work of the last month has been genuinely effective: the web-platform surface is mostly-implemented-and-verified, offline-first PWAs work end-to-end, crash isolation works, media plays, idle behavior beats every big-4 browser. What stands between feather and daily-driver use is almost entirely **shell-layer commodity features the big-4 ship as table stakes** — password management, autofill, extensions, devtools, printing — plus two architectural investments (multiprocess+site isolation, JS performance proof) that determine whether feather can ever be more than a personal browser.

## The ranked gap list — by daily-driver blocking power

### Tier 0 — hard-blocks most users committing at all
1. **Password manager absent** (§1). No credential storage, no autofill of logins. Big-4 all ship one; passkey-era users cannot function without at least one. *Cost: lane-scale-plus for a basic version (encrypted store + form-fill injection); weeks.*
2. **Extensions absent** (§1). The strategic unlock: converts passwords, ad-blocking depth, grammar tools, user scripts into community-solvable. WebExtensions API surface is a multi-month architectural project but is the single highest-leverage shell investment. *Every serious browser-alternative eventually implements it (Arc, Brave), because no team can out-build the extension ecosystem.*
3. **Form autofill absent** (§1). Checkout/registration friction on every use. *Cost: lane-scale once password storage exists (same form-detection machinery).*
4. **Sync absent** (§1). No cross-device anything. Users with a phone+desktop can't carry state. *Multi-month (account system, encryption); honestly deferrable — single-device users don't hit it.*

### Tier 1 — blocks specific daily workflows, noticed immediately
5. **Devtools unusable** (§1). The Firefox-protocol server exists but no UI. Web developers — the most likely early adopters — can't debug. *Cost: significant but bounded — servo upstream has devtools protocol work; the UI shell is the missing piece. High-value for the enthusiast audience specifically.*
6. **Printing/print-to-PDF absent** (§1). Boarding passes, receipts, documents. Users hit this within the first week. *Engine-level print pipeline absent upstream — multi-month.*
7. **Picture-in-picture absent** (§1). Video-while-working is a core modern usage pattern. *Lane-scale-plus: the media pipeline renders already; PiP is a shell surface + window management problem.*
8. **Reader mode absent** (§1). Lower frequency but a loved feature. *Lane-scale (readability algorithm is portable).*
9. **Translation absent** (§1). Users who need it NEED it; others never notice. *External API dependency — strategic decision needed (privacy posture vs Google/MS APIs).*

### Tier 2 — engine performance truth (§5, MEASURED 2026-12-01 — §5a/b/c/d)
10. **DOM mutation cost 4-8x slower than chrome — THE interactive-performance gap (measured, §5c/§5d).** Speedometer-class batteries: row creation ~7x, removal ~7x, mixed framework-shaped churn ~7.7x. Bisect pins it precisely: per-NODE structural cost (refcounted Rust nodes + reflector pairing, tree bookkeeping) — NOT FFI call overhead (only 1.9x) and NOT the JS engine. A ~2000-node framework render pass: servo 30-50ms vs chrome 5-7ms — perceptible on heavy SPAs, fine on simpler sites. *Core-architecture, multi-year-class to close fully; no lane-scale lever. Expectation-setting + workload mitigation, not engine rewrites.*
11. **JS engine EXONERATED (measured, §5a/§5b/§5d)**: numeric compute 2.5x FASTER than chrome, strings faster, regex at parity, property reads ~9x faster, pure object allocation 1.7x behind after GC tuning plateau (§:sweep). The "JS expected poor" assumption was wrong — SpiderMonkey-in-servo is competitive-to-faster everywhere except allocation bursts, and that residual is upstream-mozjs scale.
12. **Frame cadence 48.5fps vs chrome's 60 (measured, §5e)** — pipeline-clock-limited, not workload-limited: even trivial frames cost a flat 20.6ms. Perceptible as slight scroll roughness in side-by-side, not broken. *Lane-scale dig would pin whether it's a pacing constant or flat present cost — but the user-visible number is established either way.*
13. **Idle RAM floor ~180-255MB vs <150MB budget** — behind big-4 low end, structural runtime floor. *Multi-session SpiderMonkey/stylo/webrender footprint work.*

### Tier 3 — architectural liabilities (§2, §4) — don't block personal daily-driving, block any real user base
14. **No sandboxing / no site isolation** — single process, full privileges. One mozjs/GL/gstreamer exploit = every tab's data + the filesystem. *Multi-month-to-multi-quarter architectural program (multiprocess exists as bit-rotted feature; site isolation upstream-scale; sandboxing greenfield).*
15. **No phishing/malware protection** — lane-scale fix available (Safe Browsing API integration). Cheapest meaningful security win.
16. **Signal-class crashes kill the whole browser** (same root as 14), no crash aggregation — can't even measure real-world reliability.

### Tier 4 — polish gaps (§3) — cheap wins first
17. Media keys absent (MPRIS lane-scale). 18. Notification actions/click-to-focus. 19. Set-as-default flow. 20. Spellcheck absent. 21. Tab-management depth items (search, pinning).

## What is NOT a gap — counterweights worth remembering
- **Idle CPU 0.0% + hidden-tab gates**: structurally better than every big-4 browser — the design goal delivered (§5).
- **Cold start ~296ms**: at or better than big-4 (§5).
- **Multi-tab memory shape**: lazy restore + hidden shedding beat big-4 discarding (§5).
- **Rust memory safety** across the engine: eliminates vulnerability classes that drive most big-4 CVEs (§2).
- **Web-platform coverage**: substantively complete for daily use — offline-first PWAs verified end-to-end server-dead (inc-69), ~100 APIs probe-verified, media playback working incl. twitch/youtube-class MSE small-seek use, fullscreen/a11y/SW lifecycle all verified this week.
- **Differentiators big-4 lack**: workspaces, shields-with-counters, boosts, peek (§1).

## The strategic read
1. **The fastest path to daily-driver is shell commodity features, not more engine work** — the engine is ahead of the shell now. Password manager + autofill is the cheapest tier-0 pair.
2. **Measure JS performance before anything else engine-side** — the entire performance investment priority depends on that number.
3. **Extensions are the long-leverage bet** — everything else in tier 0-1 is what big-4 teams built themselves; extensions outsource it.
4. **Multiprocess is the existential investment** — security, reliability, and eventually GPU isolation all hang on it; it's the only item that determines whether feather can be more than a personal browser.
5. Safe Browsing + MPRIS + notification polish are the cheap wins to bank opportunistically.
