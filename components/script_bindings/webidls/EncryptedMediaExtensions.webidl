/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// https://w3c.github.io/encrypted-media/
//
// Stub surface: servo ships no CDM, so requestMediaKeySystemAccess always
// rejects with NotSupportedError — the spec-correct answer for a key system
// the UA cannot support. The API must exist because major video players
// (youtube-class) probe EME unconditionally during boot and die if the
// method is absent entirely. Promise<any> avoids dragging the full
// MediaKeySystemAccess object graph into a build that can never construct
// one; spec deviation is invisible to any real consumer since the promise
// never resolves.

enum MediaKeysRequirement { "required", "optional", "not-allowed" };

dictionary MediaKeySystemMediaCapability {
  DOMString contentType;
  DOMString encryptionScheme;
};

dictionary MediaKeySystemConfiguration {
  DOMString label = "";
  sequence<DOMString> initDataTypes = [];
  sequence<MediaKeySystemMediaCapability> audioCapabilities = [];
  sequence<MediaKeySystemMediaCapability> videoCapabilities = [];
  MediaKeysRequirement distinctiveIdentifier = "optional";
  MediaKeysRequirement persistentState = "optional";
  sequence<DOMString> sessionTypes = [];
};

partial interface Navigator {
  Promise<any> requestMediaKeySystemAccess(DOMString keySystem, sequence<MediaKeySystemConfiguration> supportedConfigurations);
};
