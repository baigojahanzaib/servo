# Browser gap analysis §1 — shell features vs Chrome/Edge/Firefox/Safari

Method: source-level inventory of feather shell-new (~10k lines) + servo engine capabilities, compared against the feature sets all four major browsers ship. Verdicts are FEATURE presence/absence/depth, not web-platform API coverage (that's the completeness audit).

## What feather HAS (and the big-4 baseline for comparison)

| Feature | feather | big-4 baseline | feather depth vs baseline |
|---|---|---|---|
| Tab management | YES — workspaces/spaces (named colored tab groups) + tab strip | all four: tab strips; Chrome/Edge tab groups; FF containers; Safari tab groups | COMPARABLE-or-better on grouping; missing: tab search, vertical tabs, pinned tabs?, drag between windows |
| Session restore | YES — serialized workspace/restore | all four restore tabs; FF/Chrome restore per-tab navigation history depth | PARTIAL — restores tab set + urls; per-tab back-forward depth uncertain |
| Downloads | YES — manager driven by engine download events, streaming to temp file | all four: full managers with pause/resume, danger scanning | PARTIAL — no pause/resume, no Safe-Browsing-style verdict |
| History | YES — append-only JSONL, omnibox autocomplete | all four: full indexed history + sync | PARTIAL — single-file JSONL, no eviction policy scaling story |
| Find-in-page | YES — eval-driven search bar | all four: native engine impl with highlight-all, match count, incremental | PARTIAL — eval-driven approximation; misses highlight-in-viewport quality |
| Omnibox | YES — url + history autocomplete | all four: search-engine integration, suggestions, rich entities | PARTIAL — no search suggestions, no entity answers |
| Internal pages | YES — feather:// bookmarks page etc. | all four | COMPARABLE basic |
| Permissions | YES — per-origin store + prompt plumbing | all four | COMPARABLE core |
| Ad/tracker blocking | YES — shields with live blocked counters | Edge/FF partial, Chrome minimal, Safari ITP | DIFFERENTIATOR — Brave-class feature built in |
| Boosts (per-domain CSS/JS injection) | YES | none (extensions only) | DIFFERENTIATOR |
| Peek (offscreen link preview) | YES | Arc/other niche browsers only | DIFFERENTIATOR |
| AI assistant in sidebar | YES — Chat | Edge Copilot, Chrome Gemini | COMPARABLE direction |
| Auto-update | YES — check/download/verify/apply | all four | COMPARABLE |
| Onboarding | YES | all four | yes |
| Accessibility | YES — AT-SPI bridge verified end-to-end (Linux); accesskit engine pipeline | all four: full platform a11y | PARTIAL — Linux verified; action forwarding + chrome role gaps; mac/windows unwired |
| Geolocation | YES — IP-based coarse backend | all four: OS-level precise | PARTIAL — coarse IP only |

## What feather does NOT have (ranked by daily-driver impact — detail in master doc)

1. **Password manager** — ABSENT entirely. Every big-4 browser ships one; passkeys/1Password integration impossible without extensions. For most users this alone is a daily-driver hard-block (workaround: external manager + clipboard).
2. **Autofill** (addresses/cards) — ABSENT. Checkout flows become fully manual.
3. **Extensions** — ABSENT. No WebExtensions API surface. Users cannot bring their password manager/ad-blocker/grammar tools. Strategically this is THE unlock for 1+2 and community-driven compat patching.
4. **Sync** — ABSENT. No account system, no cross-device anything.
5. **Devtools** — PARTIAL-but-unusable: servo HAS a remote devtools server (Firefox protocol, `FEATHER_DEVTOOLS` env) but there's no integrated UI — no F12. Web devs cannot use feather as a daily driver at all; everyone else hits it when debugging a broken page.
6. **Printing / print-to-PDF** — ABSENT. Engine-side print pipeline absent upstream.
7. **Reader mode** — ABSENT.
8. **Picture-in-picture** — ABSENT. Video-heavy users notice immediately.
9. **Casting** (Chromecast/AirPlay) — ABSENT; big-4 all ship some form.
10. **Tab depth items**: tab search, pinned tabs?, duplicate-tab detection, mute-tab affordances.
11. **Translation** — ABSENT (all four ship it; Chrome/Edge/Safari built-in, FF local models).
12. **Media keys / hardware media control** — unverified absent, no evidence of integration.

## Honest positioning
Feather's shell is not a toy: workspaces, shields, boosts, peek are genuinely differentiated — several big-4 browsers lack equivalents. But the missing-core list (passwords, autofill, extensions, devtools, printing, PiP) is exactly the list that determines whether a user CAN commit to a browser long-term, independent of how good the engine gets. The strategic read: **extensions support is the single highest-leverage shell investment** because it converts several hard-blocks into community-solvable problems.
