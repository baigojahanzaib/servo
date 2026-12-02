# Audit increment 83 — MSE codec-support matrix verified comprehensive; shaka-player failure root-caused to half-implemented EME surface

Windows lane, 2026-12-02. Library-targeted probes (msesupport.html / shaka.html) on the tip binary.

## MSE codec detection — comprehensive and correct

`MediaSource.isTypeSupported` consults the real gstreamer registry (honest implementation, not a static table) and answers correctly across the matrix: `video/mp4` true; avc1 codec strings true across profiles (42E01E/42c01f/64001f/640028); mp4a audio true; combined strings true; webm/vp8/vp9 true; mp2t false (correct — not in the MSE spec or servo's push-feed). `canPlayType` answers maybe/probably correctly on the same matrix. Player libraries feature-detecting codecs get truthful answers.

## shaka-player — does not run, root cause pinned exactly

`shaka.Player.isBrowserSupported()` returns **false** and `load()` rejects 4032 (CONTENT_UNSUPPORTED_BY_BROWSER). Not a codec problem (the matrix above is clean) and not a crash (the appendWindowEnd fix holds — zero panics). Minified-source inspection of the support check shows shaka structurally requires the **complete EME surface** even for clear content: `MediaKeys && navigator.requestMediaKeySystemAccess && MediaKeySystemAccess && MediaKeySystemAccess.prototype.getConfiguration` — or a native-HLS fallback path.

Servo's EME surface is half-implemented: `navigator.requestMediaKeySystemAccess` exists as a function, but `MediaKeys`/`MediaKeySystemAccess` constructors are undefined, `video.setMediaKeys` undefined, no `onencrypted`. That is consistent with inc-56's zero-EME-activity finding — the EME stack is vestigial scaffolding. Impact: shaka-using sites (a significant professional-video family) report the browser unsupported and either fall back or fail — most shaka deployments are DRM-gated anyway (Widevine licensing is impossible for us regardless), so the practical loss overlaps the already-documented DRM exclusion class. Not lane-scale: implementing the EME object graph is a large DRM-adjacent engine arc; catalogued, with the precise missing surface named for whoever picks it up.

## Net streaming-library compatibility on tip

| library | verdict |
|---|---|
| hls.js | **plays** (inc-79, visual proof) |
| dash.js | **plays** (inc-82, visual proof — post appendWindowEnd fix) |
| shaka | unsupported-browser (EME surface incomplete — structural, catalogued) |
| native HLS | architecturally broken (inc-77) — mitigated by canPlayType honesty |
| native progressive mp4/webm | plays (inc-75 sweep evidence) |

## Symptom index

- symptom: shaka-player reports browser unsupported / error 4032 despite clean codec detection → the incomplete EME object surface (this entry); check `typeof MediaKeys` before digging codecs.
