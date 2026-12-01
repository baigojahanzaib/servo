# Audit increment 77 — HLS playback architecturally broken through servosrc indirection; canPlayType lies about it

Windows lane, 2026-12-02. Empirical probe + backend error capture + source analysis.

## Evidence chain

1. Probe (`work/idbtest/hlstest.html`, mux.dev public test stream): `video src=x36xhzz.m3u8` — `MEDIA_ERR_SRC_NOT_SUPPORTED` (err=4), readyState 0, never advances. Yet `canPlayType('application/vnd.apple.mpegurl')` returns **"maybe"**.
2. Standalone gstreamer on the same machine fully discovers the stream: `gst-discoverer-1.0` on the same URL parses `application/x-hls` → MPEG-2 TS → AAC/h264, duration, seekable — the plugin chain is healthy (gsthls.dll present in the bundle).
3. Backend error captured live (`RUST_LOG` boot):
   ```
   GstHLSDemux:hlsdemux0: Could not decode stream. Invalid playlist.
   gst_hlsdemux.c(787) gst_hls_demux_process_manifest():
   Could not parse playlist. Check if the URL is correct.
   ```
   So typefind correctly detects x-hls and the demuxer gets plugged — the chain works until the demuxer must do its own work.

## Root cause

Servo never gives the real URL to the gstreamer pipeline. For `StreamType::Seekable` the playbin URI is the synthetic `servosrc://` — data is push-fed through servo's network stack (`player.rs` ~1904). For progressive mp4 this is invisible (the whole resource is one byte stream). HLS is fundamentally different: the m3u8 is a *playlist* whose entries are **relative URLs** that the demuxer must resolve and fetch itself. Resolution happens against the pipeline's URI — `servosrc://` — which is meaningless, so the variant-playlist fetch inside `process_manifest` fails: "Could not parse playlist. Check if the URL is correct."

## Why the obvious fix is not lane-scale

"Bypass servosrc and pass the real https URI for adaptive content" requires: (1) plumbing the URL through `create_player` — the player creation interface doesn't carry it at all today (push-feed design, URL lives script-side); (2) accepting the loss of servo's network integration for those streams — cookies/auth headers, cache, and in feather's case the TLS-proxy routing that all media traffic currently inherits. That is a media-network architecture decision in the same family as the MSE-seek work both lanes assessed as upstream-scale. Catalogued as part of that cluster.

## The lane-scale piece: canPlayType must stop lying

Independent of the architectural repair, the current state is worse than honest nonsupport: `canPlayType` returns "maybe" for HLS mime types (registry_scanner registers them because the demux *factory* exists in the plugin set) while playback *always* fails. Sites feature-detect exactly this way: `"maybe"` tells them native HLS works, so they skip the hls.js+MSE fallback that would at least partially play. Correcting the scanner to not claim adaptive containers makes `canPlayType` return `""`, and sites take their fallback path — strictly closer to big-4 behavior. Implemented as the companion code change in this PR series (or follow-up): HLS entries removed from registry_scanner with a comment pointing at this analysis.

## Symptom index

- symptom: m3u8 video errors immediately with err=4 despite canPlayType "maybe" → the servosrc URI indirection breaks adaptive demuxer relative resolution (this entry). Check the backend log for `hlsdemux … Invalid playlist`.
