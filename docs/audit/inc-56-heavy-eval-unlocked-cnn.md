# Audit increment 56 — heavy-site devtools eval unlocked; CNN live-stream discriminated (windows lane)

## Harness breakthrough (symptom-index correction)

The "devtools eval starves on heavy pages" symptom (inc-53) had **two separate
causes**, both now fixed/characterized:

1. **Packet-flood artifact (fixed, harness-side)**: `dt.ask` read only
   `timeout_packets` packets — heavy pages flood event packets so the budget
   expired in milliseconds, while quiet stretches blocked reads forever.
   Wall-clock-bounded reads (25s deadline, 5s socket timeout) make eval reliable
   on weather.com-class pages. All probe harnesses should use the updated dt.py.
2. **Eval-realm same-origin defect (servo-side, documented)**: eval expressions
   accessing `location` properties throw "Location's relevant Document is not
   same origin-domain with the entry settings object" on some navigated pages —
   the devtools eval enters a settings object inconsistent with the current
   document after redirects. Workaround: avoid `location` in eval expressions.
   A proper fix needs the console actor to re-resolve the current document's
   realm — devtools defect, unfiled upstream (AI ban), cataloged here.

## CNN live-stream discrimination: NOT DRM — MSE-family

Live introspection on cnn.com (now possible): 8 video elements, all progressive
mp4 loops at readyState 4 with **zero error codes** — the servo#318 seek-fix
confirmed live in production shape ("non-fatal seek failure swallowed" firing in
logs). No EME activity anywhere (`mediaKeys` unset on all elements) — DRM is
eliminated as the mechanism. The CNN Headlines live player initializes its
stream adapter (`Loading StreamInfo media_cnn_na` in console logs) but the
element never receives a playable source — no HLS/m3u8 network traffic at all,
pointing at the MSE-family architecture defect already documented as the
seek/pipeline class. Verdict: cataloged open item closed — same root family as
the known MSE architectural work, not a separate DRM wall.

## defect-6 weather.com contradiction resolved

Post-hygiene eval on weather.com: 5035 chars of rendered visible text with
**zero** ad-tech URL artifacts — the artifact does not reproduce on the main
document. Caveat: iframe contents are outside `body.innerText` scope, so the
historical observation (inside ad iframes) is not directly contradicted — but
the main-document text surface is clean. defect-6 remains downgraded-intermittent.
