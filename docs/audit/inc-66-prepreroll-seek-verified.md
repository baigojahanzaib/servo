# Inc 66 — pre-preroll seek failure: scoreboard red CLOSED empirically

## Verdict
The cnn.com hero-clip seek failure (scoreboard red: "initial-position seeks failing pre-preroll kill playback as fatal element error") is **verified fixed** — the mechanism fix landed earlier in servo#318; this increment supplies the missing empirical confirmation against the original site.

## Evidence (live cnn.com load, debug build, ~40s)
```
[mse] video sample n=1320 pts=...0:00:06.75
...
[media] non-fatal seek failure swallowed: Failed to seek to 0:00:00.000000000
[mse] video sample n=1470 pts=...0:00:09.50
... continuing to pts 0:00:14.50, presenter tick liveframes=41
```
- The exact original symptom fired: `Failed to seek to 0:00:00.000000000` — the pre-preroll init/loop seek the scoreboard isolated.
- Post-fix behavior: swallowed as non-fatal (correct per spec — nothing in the media element model allows a failed currentTime set to error the element; chrome/firefox keep playing).
- Playback advanced straight through it: pts 6.75 → 14.5s across the event, zero `PlayerEvent::Error`, zero MEDIA_ERR_DECODE. Pre-fix this exact sequence killed the element while sibling clips played.

## Notes
- The scoreboard row can now be struck. The remaining MSE family item is the large-leap seek architecture (documented, architectural — unchanged).
- Harness: real-site launch + log grep; cnn hero autoplay fires without interaction. No scrolling needed.
