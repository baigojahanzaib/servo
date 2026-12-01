# Audit increment 75 — defect-7 (autoplay trigger chains) empirically CLOSED as stale

Windows lane, 2026-12-02. Minimal-repro verification with real media on the release binary.

## Verdict

**All three autoplay chains work end-to-end.** The audit row ("site-js autoplay trigger chains fail on github/twitch — defect 7, untriaged") is stale; whatever failure existed when catalogued has been fixed by the intervening media-stack work.

Probe: `work/idbtest/autoplay.html` — three `<video>` elements with real h264 mp4 sources (test-videos.co.uk big-buck-bunny clips), measured after 9s:

| chain | result |
|---|---|
| `autoplay muted` attribute | **playing** — paused=false, currentTime=8.0, readyState=4, no error |
| `autoplay` unmuted attribute | **playing** — paused=false, currentTime=7.5, readyState=4, no error |
| js `.play()` with no user gesture | **PROMISE-RESOLVED**, playing — currentTime=8.0 |

Corroborating live-site evidence already banked: twitch hero live stream actually playing in the inc-71 visual capture (an autoplay-chain video in production shape), github hero playback advancing in the defect-8 dig telemetry.

Note the unmuted-autoplay success means servo currently doesn't enforce chrome-style autoplay policy restrictions — fine for feather's purposes (arguably the user-friendly default for a browser whose users expect video to play), but catalogued as a behavior delta vs the big-4.

## Harness note

First probe iteration was confounded: the classic googleapis gtv-videos-bucket sample mp4s now return **403** — MEDIA_ERR_SRC_NOT_SUPPORTED on all three elements initially measured the dead CDN, not autoplay. test-videos.co.uk 10-second clips are the reliable replacement. Rule: autoplay/media probes must first confirm the test media itself loads (err=none, readyState>0) before interpreting play-state results.

## Symptom index

- symptom: all videos on a test page show err=4/rs=0 regardless of chain → suspect dead/403 media source before suspecting playback machinery.
