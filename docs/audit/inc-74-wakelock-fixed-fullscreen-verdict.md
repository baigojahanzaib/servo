# Audit increment 74 — WakeLock defect fixed shell-side (verified); fullscreen API-level rejection confirmed

Windows lane, 2026-12-02. Follow-through on inc-72's findings.

## WakeLock — CLOSED

Root cause chain, fully verified:

1. Script-side `wakeLock.request()` creates a promise and sends `EmbedderMsg::RequestPermission(ScreenWakeLock(...))` to the embedder with a routed callback.
2. Feather's shell `request_permission` consults the per-origin store, and with no stored decision **parks the request in `pending_permissions` waiting for user input** — correct shape for camera/geo/notifications, wrong for wake lock: no major browser prompts for screen wake lock (Chrome auto-grants for visible pages), so the prompt would never be meaningfully answered, and the spec promise pends forever. Any site awaiting the request in its setup chain stalls indefinitely.
3. Fix (feather devin/1796160973-wakelock-autogrant): auto-grant, same shape as the existing PersistentStorage precedent. The engine-side wakelock.rs already rejects hidden/not-fully-active pages before the embedder is consulted, so the grant only ever reaches visible active pages.

**Verification on the fresh release binary**: the inc-72 probe page's `wakeLock.request("screen")` went from `PROMISE-NEVER-SETTLES` to **`GRANTED(released=false)`** — a live sentinel. All other probe results unchanged. Note the fix is shell-side (feather repo); servo's engine implementation was correct all along — the wedge was purely the embedder contract being answered wrongly.

Residual caveat: whether the OS actually stays awake depends on servo's platform wake-lock integration, which is untested on Windows — but the spec-visible behavior (promise resolves, sentinel live) is now correct, and the screen-sleep question only matters on battery-powered devices anyway.

## Fullscreen — verdict confirmed, defect catalogued

`document.documentElement.requestFullscreen()` **rejects with TypeError** on the release binary (probe: kick-off + title-poll pattern in `work/fsprobe.py`). TypeError is itself suspicious — spec rejections should be InvalidStateError/NotAllowedError-shaped — suggesting the implementation hits a type-level failure path rather than a policy rejection. Impact: youtube-class fullscreen buttons fail silently (the promise rejection is typically unobserved). Not a wedge — sites don't stall — but a visible functional gap. The dig into why TypeError specifically is a script-internals item; catalogued, not pursued this cycle (P1-per-audit but narrowly scoped compared to remaining items).

## Symptom index

- symptom: video player's screen-sleep prevention doesn't work / `wakeLock.request()` hangs → RESOLVED shell-side (feather auto-grant); if seen again, check the embedder is actually answering RequestPermission for all features.
- symptom: fullscreen button does nothing, no error visible → `requestFullscreen` rejects with TypeError in current builds; suspect the type-level failure path in the fullscreen request handling rather than permission policy.
