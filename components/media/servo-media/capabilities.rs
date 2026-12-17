/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Static media-capability answering.
//!
//! `canPlayType`, `MediaSource.isTypeSupported`, `MediaCapabilities` and the
//! media-element resource-selection type check are *capability queries*: they
//! ask what the installation can play, they do not themselves play anything.
//! Routing them through `ServoMedia::get()` initializes the whole media
//! backend on first use — on Windows/GStreamer that force-loads ~60 plugin
//! DLLs (20-40MB of images plus registry/heap) into the calling content
//! process. Pages feature-detect constantly (every hls.js/dash.js/shaka
//! player, most ad scripts, any `<source type=...>` element), so media-less
//! browsing was paying full media cost in practice.
//!
//! The answers, however, are a pure function of the shipped plugin set, which
//! is fixed for a given build. This module answers from a static table whose
//! contents are the exact output of the GStreamer registry scanner
//! (`registry_scanner.rs`) run against the curated shipping plugin payload
//! (extracted empirically with GST_PLUGIN_SYSTEM_PATH pointed at the deployed
//! plugin directory, 2026-12-17). Actual playback still initializes the
//! backend lazily on demand — only the capability queries are intercepted.
//!
//! Maintenance: if the shipped plugin manifest changes, regenerate the table
//! by running the `print_scanner_table` test in servo-media-gstreamer with
//! GST_PLUGIN_SYSTEM_PATH pointed at the new payload.

use data_url::mime::Mime;

use crate::SupportsMediaType;

const SUPPORTED_MIME_TYPES: &[&str] = &[
    "application/ogg",
    "audio/aac",
    "audio/flac",
    "audio/mp1",
    "audio/mp2",
    "audio/mp3",
    "audio/mp4",
    "audio/mpeg",
    "audio/ogg",
    "audio/opus",
    "audio/vnd.wav",
    "audio/wav",
    "audio/webm",
    "audio/x-ac3",
    "audio/x-flac",
    "audio/x-m4a",
    "audio/x-mp3",
    "audio/x-mpeg",
    "audio/x-vorbis+ogg",
    "audio/x-wav",
    "video/3gpp",
    "video/flv",
    "video/mp4",
    "video/mpeg",
    "video/ogg",
    "video/webm",
    "video/x-flv",
    "video/x-m4v",
    "video/x-matroska",
    "video/x-msvideo",
];

/// Codec strings as the registry scanner emits them: a trailing `*` is a
/// prefix wildcard (e.g. `avc*` matches `avc1.42E01E`), otherwise exact.
const SUPPORTED_CODECS: &[&str] = &[
    "1",
    "audio/mp3",
    "av01*",
    "avc*",
    "dvh1*",
    "dvhe*",
    "h265",
    "hev1*",
    "hvc1*",
    "mp4a*",
    "mp4v*",
    "mpeg",
    "opus",
    "theora",
    "vorbis",
    "vp08*",
    "vp09*",
    "vp8",
    "vp8.0",
    "vp9",
    "vp9.0",
    "x-h264",
    "x-h265",
    "x-opus",
    "x-vorbis",
    "x-vp8",
    "x-vp9",
];

fn is_codec_supported(codec: &str) -> bool {
    SUPPORTED_CODECS.iter().any(|entry| match entry.strip_suffix('*') {
        Some(prefix) => codec.starts_with(prefix),
        None => *entry == codec,
    })
}

/// Answers the same query as `Backend::can_play_type` with identical
/// semantics (mime parse failure or unsupported container -> No; container
/// with no codecs parameter -> Maybe; all codecs supported -> Probably),
/// without touching the media backend.
pub fn can_play_type_static(media_type: &str) -> SupportsMediaType {
    if let Ok(mime) = media_type.parse::<Mime>() {
        let mime_type = format!("{}/{}", mime.type_, mime.subtype);
        let codecs: Vec<&str> = match mime.get_parameter("codecs") {
            Some(codecs) => codecs.split(',').map(|codec| codec.trim()).collect(),
            None => vec![],
        };

        if SUPPORTED_MIME_TYPES.contains(&mime_type.as_str()) {
            if codecs.is_empty() {
                return SupportsMediaType::Maybe;
            } else if codecs.iter().all(|codec| is_codec_supported(codec)) {
                return SupportsMediaType::Probably;
            } else {
                return SupportsMediaType::No;
            }
        }
    }
    SupportsMediaType::No
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_table_matches_scanner_semantics() {
        // h264-in-mp4: the ubiquitous case — Probably.
        assert_eq!(
            can_play_type_static("video/mp4; codecs=\"avc1.42E01E\""),
            SupportsMediaType::Probably
        );
        // Container alone: Maybe.
        assert_eq!(
            can_play_type_static("video/mp4"),
            SupportsMediaType::Maybe
        );
        // Unknown codec in known container: No.
        assert_eq!(
            can_play_type_static("video/mp4; codecs=\"xxunknown\""),
            SupportsMediaType::No
        );
        // Unknown container: No.
        assert_eq!(
            can_play_type_static("video/x-nonsense"),
            SupportsMediaType::No
        );
        // Garbage: No.
        assert_eq!(can_play_type_static(""), SupportsMediaType::No);
        // VP9 RFC6381 form through the wildcard.
        assert_eq!(
            can_play_type_static("video/webm; codecs=\"vp09.00.51.08\""),
            SupportsMediaType::Probably
        );
        // HLS stays unclaimed — the scanner deliberately does not register
        // it (native playback is broken through servosrc; claiming suppresses
        // working hls.js fallbacks).
        assert_eq!(
            can_play_type_static("application/vnd.apple.mpegurl"),
            SupportsMediaType::No
        );
    }
}
