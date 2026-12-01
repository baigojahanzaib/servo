# Browser gap analysis §3 — platform integration vs big-4

| Integration | feather | big-4 baseline | verdict |
|---|---|---|---|
| Desktop notifications | YES — native freedesktop dbus notifications on Linux (gdbus subprocess, fire-and-forget) + in-chrome toast fallback | all four: full native notification centers with actions, persistence, grouping | PARTIAL — no action buttons, no click-to-focus, no persistence in the OS center history, no per-site notification permission UX depth |
| OS light/dark theme | YES — OS theme probe, live palette switching | all four | YES core |
| GPU hardware acceleration | YES — GL compositing through surfman, renderer/vendor self-diagnostics; llvmpipe fallback | all four: mature multi-backend GPU stacks (Vulkan/D3D/Metal) with per-driver blocklists | PARTIAL — no driver blocklist, no fallback heuristics, video decode acceleration platform-dependent (videotoolbox mac / d3d11 win paths exist in media layer; Linux VA-API unverified) |
| Media keys (play/pause hardware keys, lock-screen controls) | ABSENT — no MPRIS integration found | all four: full platform media session integration | ABSENT — MPRIS on Linux is lane-scale (dbus interface, well-documented); mac/windows equivalents per-platform |
| MediaSession API (the engine half) | PARTIAL — metadata surface exists upstream (audit tables) | all four: full metadata + artwork + action routing | PARTIAL — even where engine works, no OS bridge exists to show it |
| Default-browser / file associations | PARTIAL — .desktop file in Linux packaging | all four: first-run default-browser flows, OS-level deep integration | PARTIAL — no in-app set-as-default flow verified |
| Installer/update experience | YES — deb + AppImage packaging, in-app auto-update with verify/apply | all four: silent background update | PARTIAL — no delta updates, no rollback |
| Printing integration | ABSENT (see §1) | all four | ABSENT |
| OS spellcheck | ABSENT | all four: hunspell/OS spellcheck | ABSENT |
| OS password/credential integration | ABSENT (see §1 — no password manager at all) | all four integrate with platform credential stores (Keychain, Windows Hello) | ABSENT |
| Screen sharing / capture | engine getUserMedia surface partial, capture path unverified | all four full | unverified-likely-absent |
| Idle/power behavior | DIFFERENTIATOR — the design target (~0% idle CPU, <150MB idle) with a11y daemons correctly gated; no other browser optimizes for this | all four are notoriously power-hungry | POTENTIAL WIN — needs measurement verification (§5) |

## Biggest lane-scale wins available here
1. **MPRIS media keys on Linux** — documented dbus interface, the media pipeline already tracks playback state. Days not weeks.
2. **Notification click-to-focus + action buttons** — incremental dbus polish.
3. **Set-as-default-browser flow** — xdg-settings plumbing, lane-scale.

Everything else is either platform-scale (GPU driver blocklists, delta updates) or absent-because-engine-absent (printing, spellcheck).
