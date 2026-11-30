/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// https://w3c.github.io/media-capabilities/

enum MediaDecodingType { "file", "media-source", "webrtc" };

dictionary VideoConfiguration {
  required DOMString contentType;
  required unsigned long width;
  required unsigned long height;
  required unsigned long long bitrate;
  required double framerate;
};

dictionary AudioConfiguration {
  required DOMString contentType;
  DOMString channels;
  unsigned long long bitrate;
  unsigned long samplerate;
};

dictionary MediaDecodingConfiguration {
  required MediaDecodingType type;
  VideoConfiguration video;
  AudioConfiguration audio;
};

dictionary MediaCapabilitiesDecodingInfo {
  boolean supported;
  boolean smooth;
  boolean powerEfficient;
};

[Exposed=(Window,Worker), Pref="dom_mediacapabilities_enabled"]
interface MediaCapabilities {
  [Throws] Promise<MediaCapabilitiesDecodingInfo> decodingInfo(MediaDecodingConfiguration configuration);
};

partial interface Navigator {
  [SameObject] readonly attribute MediaCapabilities mediaCapabilities;
};

partial interface WorkerNavigator {
  [SameObject] readonly attribute MediaCapabilities mediaCapabilities;
};
